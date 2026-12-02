use compograph_interact::GraphInput;
use compograph_types::{Point2, Vec2};
use cpui::{Key, Ui};

/// Logical pixels per wheel notch when normalizing scroll deltas.
const WHEEL_NOTCH_PX: f32 = 60.0;

/// Converts a CPUI viewport position into kernel coordinates.
pub fn to_point(pos: (f32, f32)) -> Point2 {
    Point2::new(pos.0, pos.1)
}

/// Converts a CPUI delta into a kernel vector.
pub fn to_vec(delta: (f32, f32)) -> Vec2 {
    Vec2::new(delta.0, delta.1)
}

/// Collects the current frame's pointer, wheel and dismissal inputs.
///
/// The caller feeds each returned value to
/// [`apply_input`](compograph_interact::apply_input) with its own hit-testing
/// closure, camera and viewport size. Pointer movement is always reported when
/// the pointer is inside the window; press, release and wheel events only
/// fire on their frames, matching the kernel's edge-triggered expectations.
/// Vertical scroll zooms (scroll down zooms out); Escape dismisses.
pub fn collect_inputs(ui: &Ui) -> Vec<GraphInput> {
    let input = ui.input();
    let mut out = Vec::new();
    if let Some(pos) = input.pointer {
        let at = to_point(pos);
        out.push(GraphInput::PointerMove(at));
        if input.pressed {
            out.push(GraphInput::PointerPress {
                at,
                additive: input.shift,
            });
        }
        if input.released {
            out.push(GraphInput::PointerRelease);
        }
        if input.scroll != 0.0 {
            out.push(GraphInput::Wheel {
                delta: input.scroll / WHEEL_NOTCH_PX,
                at,
            });
        }
    }
    if ui.key_pressed(Key::Escape) {
        out.push(GraphInput::Dismiss);
    }
    out
}
