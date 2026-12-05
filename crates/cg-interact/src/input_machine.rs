//! Host-agnostic input events and the interaction state machine.
//!
//! Host adapters translate platform events (a retained-mode host's
//! pointer/scroll events, an immediate-mode widget's event results) into
//! [`GraphInput`] values and feed
//! them to [`apply_input`]. The machine only touches kernel state — selection,
//! drag, box select, pan and camera — so the same semantics run on every host
//! and in headless tests.

use compograph_graph::NodeIndex;
use compograph_render::Camera;
use compograph_types::{Point2, Vec2};

use crate::input::{BoxSelectState, DragState, InteractLocks, SelectMode, SelectionState};
use crate::policy::{apply_point_select, can_begin_drag, can_grab_node, should_clear_on_blank};

/// A host-agnostic pointer or gesture input.
#[derive(Clone, Copy, Debug)]
pub enum GraphInput {
    /// Pointer moved without a button pressed.
    PointerMove(Point2),
    /// Primary press at the given world position.
    PointerPress { at: Point2, additive: bool },
    /// Primary release.
    PointerRelease,
    /// Scroll or trackpad zoom around the anchored world position.
    Wheel { delta: f32, at: Point2 },
    /// Pan gesture by a viewport delta.
    Pan { delta: Vec2 },
    /// Escape or click-outside dismissal.
    Dismiss,
}

/// Tunable gesture parameters; defaults preserve the historical behavior.
#[derive(Clone, Copy, Debug)]
pub struct InteractPolicy {
    /// Base of the wheel zoom factor per scroll notch.
    pub zoom_base: f32,
    /// Viewport distance under which a press-release counts as a tap.
    pub tap_threshold: f32,
    /// Whether dragged nodes snap to the model-space grid.
    pub snap_to_grid: bool,
    /// Grid cell size in model units; used only when `snap_to_grid` is set.
    pub grid_size: f32,
}

impl Default for InteractPolicy {
    fn default() -> Self {
        Self {
            zoom_base: 1.15,
            tap_threshold: 4.0,
            snap_to_grid: false,
            grid_size: 16.0,
        }
    }
}

impl InteractPolicy {
    /// Policy with grid snapping enabled at the given cell size.
    pub fn with_grid(mut self, grid_size: f32) -> Self {
        self.snap_to_grid = grid_size.is_finite() && grid_size > 0.0;
        if self.snap_to_grid {
            self.grid_size = grid_size;
        }
        self
    }
}

/// What a processed input changed, so hosts know whether to repaint, run
/// layout, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractionOutcome {
    /// The interaction state or camera moved; the next frame must repaint.
    pub changed: bool,
    /// A drag moved a node; the layout layer should refine around it.
    pub node_dragged: bool,
    /// The box select finished; consumers should re-read the selection.
    pub selection_changed: bool,
}

/// Composite interaction state the machine advances.
#[derive(Default)]
pub struct InteractState {
    pub selection: SelectionState,
    pub drag: DragState,
    pub box_select: BoxSelectState,
    pub locks: InteractLocks,
    pub mode: SelectMode,
    /// Press position of the active gesture, in viewport coordinates.
    press_at: Option<Point2>,
}

/// Applies one input to the interaction state, camera and hit set.
///
/// `node_at` resolves hit testing: it returns the node under a viewport
/// position, or `None` for blank canvas. The camera is mutated for zoom and
/// pan inputs; the state machine owns the rest.
pub fn apply_input(
    state: &mut InteractState,
    camera: &mut Camera,
    policy: &InteractPolicy,
    input: GraphInput,
    viewport_size: Vec2,
    node_at: impl Fn(Point2) -> Option<NodeIndex>,
) -> InteractionOutcome {
    let mut outcome = InteractionOutcome::default();
    match input {
        GraphInput::PointerMove(_) => {}
        GraphInput::PointerPress { at, additive } => {
            state.press_at = Some(at);
            if let Some(node) = node_at(at) {
                if can_grab_node(&state.locks) {
                    apply_point_select(&mut state.selection, state.mode, node, additive);
                    outcome.selection_changed = true;
                    if can_begin_drag(&state.locks) {
                        state.drag.begin(node, Vec2::ZERO);
                    }
                }
            } else if should_clear_on_blank(&state.locks, additive) {
                state.selection.clear();
                outcome.selection_changed = true;
            }
            outcome.changed = true;
        }
        GraphInput::PointerRelease => {
            state.press_at = None;
            if state.box_select.end().is_some() {
                outcome.selection_changed = true;
            }
            if state.drag.end().is_some() {
                outcome.node_dragged = true;
            }
        }
        GraphInput::Wheel { delta, at } => {
            let factor = policy.zoom_base.powf(-delta);
            camera.zoom_at(viewport_size, at, factor);
            outcome.changed = true;
        }
        GraphInput::Pan { delta } => {
            camera.pan_by(delta);
            outcome.changed = true;
        }
        GraphInput::Dismiss => {
            state.box_select.cancel();
            state.drag.end();
            if state.locks.can_deselect() {
                state.selection.clear();
                outcome.selection_changed = true;
            }
            outcome.changed = true;
        }
    }
    outcome
}
