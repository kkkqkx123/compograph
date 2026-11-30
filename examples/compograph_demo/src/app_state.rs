//! Application state: constants, root view data, and construction.
//!
//! This module owns the `GraphWindow` fields, the panel constants, and the
//! small helpers every other view module builds on. Painting, algorithm
//! dispatch, and file dialogs live in the sibling modules; nothing here
//! paints or runs algorithms.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use compograph_graph::{
    ChangeFilter, ClusterMetric, GraphChangeEvent, GraphStore, Linkage, NodeIndex,
};
use compograph_host_gpui::{
    GraphHub, LayoutDriver, subscribe_graph, subscribe_repaint, update_graph,
};
use compograph_interact::{BoxSelectState, DragState, InteractLocks, SelectMode, SelectionState};
use compograph_layout::LayoutRegistry;
use compograph_render::{
    BypassStore, Camera, DetailLevel, EdgeMapper, EdgeStylePatch, FrameMetrics, ImageCache,
    LodParams, NodeStylePatch, RetainedCache, SpatialIndex, StyleMapper, StyleSheet,
};
use compograph_types::{Point2, Vec2};
use gpui_kit::{AppContext, Context, Entity, FocusHandle, Subscription, Task};

use crate::algo_panel::EdgePair;
use crate::frame_plans::StructureCache;

/// Node count of the built-in smoke scene.
pub(crate) const DEMO_NODE_COUNT: usize = 12;

/// Clicks shorter than this viewport distance count as taps, not box selects.
pub(crate) const TAP_THRESHOLD: f32 = 4.0;

/// Key dismissing the current selection and any in-progress box select.
pub(crate) const DISMISS_KEY: &str = "escape";

/// PageRank refinement rounds per panel run.
pub(crate) const PAGERANK_ITERATIONS: usize = 20;

/// Markov inflation per panel run; larger values yield finer groups.
pub(crate) const MARKOV_INFLATION: f32 = 2.0;

/// Markov iteration budget per panel run.
pub(crate) const MARKOV_ITERATIONS: usize = 20;

/// K-means iteration budget per panel run.
pub(crate) const KMEANS_ITERATIONS: usize = 20;

/// Affinity propagation damping per panel run.
pub(crate) const AFFINITY_DAMPING: f32 = 0.5;

/// Affinity propagation iteration budget per panel run.
pub(crate) const AFFINITY_ITERATIONS: usize = 100;

/// Default cluster count for k-means panel runs.
pub(crate) const CLUSTER_K_DEFAULT: usize = 2;

/// Largest cluster count selectable from the panel.
pub(crate) const CLUSTER_K_MAX: usize = 10;

/// Default distance threshold for hierarchical and metric panel runs.
pub(crate) const CLUSTER_THRESHOLD_DEFAULT: f32 = 120.0;

/// Step of the panel threshold controls, in model units.
pub(crate) const CLUSTER_THRESHOLD_STEP: f32 = 20.0;

/// Largest distance threshold selectable from the panel.
pub(crate) const CLUSTER_THRESHOLD_MAX: f32 = 1000.0;

/// Damping step of the panel controls, clamped to the unit interval.
pub(crate) const DAMPING_STEP: f32 = 0.05;

/// Default K for the K-th shortest cost panel run.
pub(crate) const PATH_K_DEFAULT: usize = 2;

/// Largest K selectable for the K-th shortest cost panel run.
pub(crate) const PATH_K_MAX: usize = 10;

/// Default path count cap for the bounded simple-path panel run.
pub(crate) const SIMPLE_LIMIT_DEFAULT: usize = 5;

/// Largest path count cap selectable for the bounded simple-path panel run.
pub(crate) const SIMPLE_LIMIT_MAX: usize = 20;

/// Default alpha for the weighted degree panel run.
pub(crate) const WEIGHTED_ALPHA_DEFAULT: f32 = 0.5;

/// Fuzziness exponent for the fuzzy C-means panel run.
pub(crate) const FUZZY_M: f32 = 2.0;
/// Step of the weighted alpha panel controls.
pub(crate) const WEIGHTED_ALPHA_STEP: f32 = 0.1;

/// Magnification applied to exported images.
pub(crate) const EXPORT_SCALE: f32 = 2.0;

/// True when the pressed key dismisses the selection.
pub(crate) fn is_dismiss_key(key: &str) -> bool {
    key == DISMISS_KEY
}

/// Ordinal of `node` within the sorted store order, for endpoint slots.
pub(crate) fn endpoint_slot(ids: &[NodeIndex], node: NodeIndex) -> Option<usize> {
    ids.iter().position(|candidate| *candidate == node)
}

/// Directory the file dialogs open in, falling back to scratch space.
pub(crate) fn working_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/tmp"))
}

/// Root view that owns the graph state and draws the canvas.
pub(crate) struct GraphWindow {
    pub(crate) store: Entity<GraphStore>,
    /// Subscription point the adapter emits drained store events through.
    pub(crate) hub: Entity<GraphHub>,
    pub(crate) layout: Entity<LayoutDriver>,
    /// Kept alive so structural edits keep repainting the window.
    pub(crate) _refresh: Subscription,
    /// Kept alive so background layout passes repaint the window.
    pub(crate) _layout_observer: Subscription,
    /// Kept alive so structural edits invalidate the retained paint cache.
    pub(crate) _structure_mark: Subscription,
    pub(crate) camera: Camera,
    pub(crate) viewport: Vec2,
    /// Arms a one-shot view fit for the next animated layout completion.
    pub(crate) fit_on_settle: bool,
    /// Whether the previous frame still stepped a layout transition.
    pub(crate) was_settling: bool,
    pub(crate) drag: DragState,
    pub(crate) rubber: BoxSelectState,
    pub(crate) selection: SelectionState,
    pub(crate) selected_edges: Vec<(NodeIndex, NodeIndex)>,
    pub(crate) select_mode: SelectMode,
    pub(crate) locks: InteractLocks,
    pub(crate) neighbor_hops: usize,
    pub(crate) neighbor_nodes: BTreeSet<NodeIndex>,
    pub(crate) neighbor_edges: Vec<(NodeIndex, NodeIndex)>,
    pub(crate) spatial: SpatialIndex,
    pub(crate) focus: FocusHandle,
    pub(crate) layouts: Vec<&'static str>,
    pub(crate) menu_open: bool,
    pub(crate) sheet: StyleSheet,
    pub(crate) mapper: StyleMapper,
    pub(crate) edge_mapper: EdgeMapper,
    pub(crate) bypass: BypassStore,
    pub(crate) hovered: Option<NodeIndex>,
    pub(crate) hover_anchor: Point2,
    pub(crate) algo_nodes: HashMap<NodeIndex, NodeStylePatch>,
    pub(crate) algo_edges: HashMap<EdgePair, EdgeStylePatch>,
    pub(crate) algo_summary: String,
    pub(crate) algo_busy: bool,
    pub(crate) algo_generation: u64,
    pub(crate) algo_task: Option<Task<()>>,
    pub(crate) io_task: Option<Task<()>>,
    pub(crate) algo_start: usize,
    pub(crate) algo_goal: usize,
    pub(crate) damping: f32,
    pub(crate) cluster_k: usize,
    pub(crate) cluster_metric: ClusterMetric,
    pub(crate) cluster_threshold: f32,
    pub(crate) linkage: Linkage,
    pub(crate) weighted_alpha: f32,
    pub(crate) weighted_directed: bool,
    pub(crate) path_k: usize,
    pub(crate) simple_limit: usize,
    pub(crate) io_message: String,
    pub(crate) lod: DetailLevel,
    pub(crate) lod_params: LodParams,
    pub(crate) aggregate: bool,
    pub(crate) retained: RetainedCache,
    pub(crate) structure_version: u64,
    /// Structure-derived data reused until the structure changes.
    pub(crate) structure_cache: Option<StructureCache>,
    pub(crate) style_version: u64,
    pub(crate) spatial_version: Option<u64>,
    pub(crate) metrics: FrameMetrics,
    pub(crate) export_message: String,
    pub(crate) waypoints: compograph_render::WaypointStore,
    pub(crate) images: ImageCache,
}

impl GraphWindow {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let store = cx.new(|_| GraphStore::new());
        let hub = cx.new(|_| GraphHub);
        // Seed the demo scene. Each mutation lands in the store's event log,
        // and update_graph forwards it through the hub for the layout driver.
        update_graph(&store, &hub, cx, |graph| {
            for ordinal in 0..DEMO_NODE_COUNT {
                graph.add_node(format!("n{ordinal}"));
            }
            let node_ids: Vec<_> = graph.node_ids().collect();
            for pair in node_ids.windows(2) {
                graph.add_edge(pair[0], pair[1], 1.0);
            }
        });
        let layouts = LayoutRegistry::with_defaults().names();
        let first = layouts.first().copied().unwrap_or("force");
        let engine = LayoutRegistry::engine_for(first).expect("default layout is registered");
        let layout = cx.new(|cx| LayoutDriver::new(cx, &store, &hub, engine));
        // Structural edits repaint the window directly, independently of the
        // position changes the layout driver reports.
        let refresh = subscribe_repaint(cx, &hub, &store);
        // Structural edits also invalidate the retained paint cache, so a
        // later topology change can never reuse plans from before the edit.
        // The counter is the structure generation: every accepted mutation
        // moves it exactly once through this subscription.
        let structure_mark =
            subscribe_graph(
                cx,
                &hub,
                ChangeFilter::ALL,
                |this, event, _cx| match event {
                    GraphChangeEvent::NodeAttrChanged(_)
                    | GraphChangeEvent::EdgeAttrChanged(_)
                    | GraphChangeEvent::NodeClassChanged(_)
                    | GraphChangeEvent::EdgeClassChanged(_) => {
                        this.style_version += 1;
                        this.retained.mark_structure();
                    }
                    _ => {
                        this.structure_version += 1;
                        this.retained.mark_structure();
                    }
                },
            );
        let layout_observer = cx.observe(&layout, |_this, _entity, cx| {
            cx.notify();
        });
        let view = Self {
            store,
            hub,
            layout,
            _refresh: refresh,
            _structure_mark: structure_mark,
            _layout_observer: layout_observer,
            camera: Camera::new(Point2::ZERO, 1.0),
            viewport: Vec2::new(1024.0, 768.0),
            fit_on_settle: false,
            was_settling: false,
            drag: DragState::default(),
            rubber: BoxSelectState::default(),
            selection: SelectionState::default(),
            selected_edges: Vec::new(),
            select_mode: SelectMode::Single,
            locks: InteractLocks::default(),
            neighbor_hops: 1,
            neighbor_nodes: BTreeSet::new(),
            neighbor_edges: Vec::new(),
            spatial: SpatialIndex::new(48.0),
            focus: cx.focus_handle(),
            layouts,
            menu_open: false,
            sheet: StyleSheet::default(),
            mapper: StyleMapper::default(),
            edge_mapper: EdgeMapper::new(),
            bypass: BypassStore::new(),
            hovered: None,
            hover_anchor: Point2::ZERO,
            algo_nodes: HashMap::new(),
            algo_edges: HashMap::new(),
            algo_summary: "no algorithm run yet".to_string(),
            algo_busy: false,
            algo_generation: 0,
            algo_task: None,
            io_task: None,
            algo_start: 0,
            algo_goal: 1,
            damping: 0.85,
            cluster_k: CLUSTER_K_DEFAULT,
            cluster_metric: ClusterMetric::Euclidean,
            cluster_threshold: CLUSTER_THRESHOLD_DEFAULT,
            linkage: Linkage::Min,
            weighted_alpha: WEIGHTED_ALPHA_DEFAULT,
            weighted_directed: false,
            path_k: PATH_K_DEFAULT,
            simple_limit: SIMPLE_LIMIT_DEFAULT,
            io_message: String::new(),
            lod: DetailLevel::Full,
            lod_params: LodParams::default(),
            aggregate: false,
            retained: RetainedCache::new(false),
            structure_version: 0,
            structure_cache: None,
            style_version: 0,
            spatial_version: None,
            metrics: FrameMetrics::new(30),
            export_message: String::new(),
            waypoints: compograph_render::WaypointStore::new(),
            images: compograph_render::ImageCache::new(),
        };
        view.layout.update(cx, |driver, cx| {
            driver.request_refine(&view.store, cx);
        });
        view
    }

    pub(crate) fn viewport_point(position: gpui_kit::Point<gpui_kit::Pixels>) -> Point2 {
        Point2::new(f32::from(position.x), f32::from(position.y))
    }

    pub(crate) fn hit_radius(&self) -> f32 {
        (24.0 / self.camera.zoom).max(4.0)
    }

    pub(crate) fn switch_layout(&mut self, name: &'static str, cx: &mut Context<Self>) {
        let Some(engine) = LayoutRegistry::engine_for(name) else {
            return;
        };
        let store = self.store.clone();
        self.layout.update(cx, |driver, cx| {
            driver.set_engine_animated(
                &store,
                engine,
                24,
                compograph_layout::Easing::CubicInOut,
                cx,
            );
        });
        self.fit_on_settle = true;
        self.menu_open = false;
        cx.notify();
    }
}

/// Smoke-run configuration, set in `main` when `--smoke-frames` is passed.
pub(crate) struct SmokeRun {
    frames: usize,
    start: Instant,
}

static SMOKE: OnceLock<SmokeRun> = OnceLock::new();
static SMOKE_FRAMES_DONE: AtomicUsize = AtomicUsize::new(0);

impl GraphWindow {
    /// Arms the smoke counter for a run of `frames` rendered frames.
    pub(crate) fn smoke_run_start(frames: usize) {
        let _ = SMOKE.set(SmokeRun {
            frames,
            start: Instant::now(),
        });
    }

    /// Counts one full frame pipeline in smoke mode and quits when done.
    pub(crate) fn smoke_frame_tick(&self, cx: &mut Context<Self>) {
        let Some(smoke) = SMOKE.get() else {
            return;
        };
        let done = SMOKE_FRAMES_DONE.fetch_add(1, Ordering::SeqCst) + 1;
        if done == smoke.frames {
            let elapsed = smoke.start.elapsed();
            println!(
                "smoke: {} frames in {:.2?} (avg {:.2?}/frame)",
                smoke.frames,
                elapsed,
                elapsed / smoke.frames as u32
            );
            cx.quit();
        }
    }
}
