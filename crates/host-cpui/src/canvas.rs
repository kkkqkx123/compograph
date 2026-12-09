use compograph_geometry::{sample_cubic_bezier, sample_quadratic_bezier};
use compograph_graph::NodeIndex;
use compograph_render::GraphTokens;
use compograph_render::NodeContent;
use compograph_render::commands::{
    PaintCommand, PaintFill, ResolvedPlans, emit_paint_with_content,
};
use compograph_render::convex_fill_pieces;
use compograph_render::image::{ImageCache, ImageStatus};
use compograph_render::minimap::MinimapView;
use compograph_render::text::{PaintedEdgeLabel, PaintedLabel};
use compograph_render::view::plans::{
    PaintedArrow, PaintedContainer, PaintedEdge, PaintedNode, PaintedRubberBand,
};
use compograph_types::Point2;
use cpui::{Color, Font, Frame, Rect, Response, Sizing, Stroke, Ui};

/// Paints one frame of resolved screen-pixel plans onto a CPUI frame.
///
/// The kernel translates plans into a flat buffer of framework-agnostic
/// [`PaintCommand`]s; this module translates each command onto
/// `cpui_render::Frame` calls. Paint order follows the command buffer:
/// containers, edges, arrowheads, nodes, labels, rubber band.
///
/// `content_of` supplies optional rich content per node; returning none
/// keeps the plain shape-and-label rendering.
///
/// Call it from `App::paint` for the tag declared by [`show_graph`]; `clip`
/// is the frame bounds (or a tighter scissor when the graph shares its area).
pub fn paint_graph(
    frame: &mut Frame<'_>,
    clip: Rect,
    plans: &ResolvedPlans,
    images: &ImageCache,
    tokens: &GraphTokens,
    content_of: impl Fn(NodeIndex) -> Option<NodeContent>,
) {
    let mut commands = Vec::new();
    emit_paint_with_content(plans, images, tokens, content_of, &mut commands);
    for command in &commands {
        paint_command(frame, clip, command, images);
    }
}

/// Declares the graph area inside `App::ui` and pairs it with [`paint_graph`].
///
/// The application paints the area by calling [`paint_graph`] from its
/// `App::paint` when the tag matches. `revision` should move whenever the
/// painted content does (for example the driver's
/// [`positions_version`](crate::LayoutDriver::positions_version)), so frames
/// without changes reuse the retained layer.
pub fn show_graph(
    ui: &mut Ui,
    tag: u32,
    width: impl Into<Sizing>,
    height: impl Into<Sizing>,
    revision: u64,
) -> Response {
    ui.custom_area(tag, width, height)
        .revision(revision)
        .response()
}

/// Builds the resolved-plan container for one frame from its parts. The
/// painting entry owns no layout or style state: callers pass fully resolved
/// screen pixel plans, which are translated into paint commands and painted.
#[allow(clippy::too_many_arguments)]
pub fn resolve_plans(
    containers: Vec<PaintedContainer>,
    nodes: Vec<PaintedNode>,
    edges: Vec<PaintedEdge>,
    arrows: Vec<PaintedArrow>,
    labels: Vec<PaintedLabel>,
    edge_labels: Vec<PaintedEdgeLabel>,
    rubber_band: Option<PaintedRubberBand>,
    minimap: Option<MinimapView>,
) -> ResolvedPlans {
    ResolvedPlans {
        containers,
        nodes,
        edges,
        arrows,
        labels,
        edge_labels,
        rubber_band,
        minimap,
    }
}

/// Converts a kernel `0xRRGGBB` hex into a CPUI color,
/// applying the command-level opacity on top.
pub fn hex_to_color(hex: u32, opacity: f32) -> Color {
    let rgb = hex & 0x00FF_FFFF;
    Color::hex(rgb).alpha(opacity.clamp(0.0, 1.0))
}

fn paint_command(frame: &mut Frame<'_>, clip: Rect, command: &PaintCommand, images: &ImageCache) {
    match command {
        PaintCommand::Quad {
            rect_origin,
            rect_size,
            fill,
            radius,
            opacity,
        } => {
            let rect = Rect::new(rect_origin.x, rect_origin.y, rect_size.x, rect_size.y);
            let color = fill_to_color(fill, *opacity);
            if *radius > 0.0 {
                frame.rounded(rect, *radius, color);
            } else {
                frame.rect(rect, color);
            }
        }
        PaintCommand::Outline {
            points,
            width,
            color,
            opacity,
            closed,
        } => {
            let color = hex_to_color(*color, *opacity);
            frame.stroke(&stroke_path(points, *closed), *width, color, clip);
        }
        PaintCommand::Curve {
            start,
            bends,
            ctrl_a,
            ctrl_b,
            end,
            width,
            color,
            opacity,
        } => {
            let flat = flatten_curve(*start, bends, *ctrl_a, *ctrl_b, *end);
            let color = hex_to_color(*color, *opacity);
            frame.stroke(&stroke_path(&flat, false), *width, color, clip);
        }
        PaintCommand::Triangles { polygons, color } => {
            let fill = hex_to_color(*color, 1.0);
            for corners in polygons {
                let points: Vec<(f32, f32)> =
                    corners.iter().map(|point| (point.x, point.y)).collect();
                if points.len() >= 3 {
                    frame.polygon(&points, fill, clip);
                }
            }
        }
        PaintCommand::Polygon {
            points,
            fill,
            opacity,
        } => {
            let color = fill_to_color(fill, *opacity);
            for piece in convex_fill_pieces(points) {
                let coords: Vec<(f32, f32)> =
                    piece.iter().map(|point| (point.x, point.y)).collect();
                if coords.len() >= 3 {
                    frame.polygon(&coords, color, clip);
                }
            }
        }
        PaintCommand::Image {
            key,
            rect_origin,
            rect_size,
            clip_origin,
            clip_size,
            opacity,
        } => {
            let Some(entry) = images.entry_by_key(*key) else {
                return;
            };
            if entry.status != ImageStatus::Ready {
                return;
            }
            let Some(pixels) = entry.pixels() else {
                return;
            };
            let rect = Rect::new(rect_origin.x, rect_origin.y, rect_size.x, rect_size.y);
            let node_clip = Rect::new(clip_origin.x, clip_origin.y, clip_size.x, clip_size.y);
            let visible = clip.intersect(node_clip);
            frame.with_opacity(*opacity, |frame| {
                frame.pixels_scaled(rect, entry.width, entry.height, pixels, visible);
            });
        }
        PaintCommand::Text {
            at,
            content,
            size,
            color,
            plate,
            angle: _,
        } => {
            paint_text(
                frame,
                clip,
                at,
                content,
                *size,
                hex_to_color(*color, 1.0),
                *plate,
            );
        }
    }
}

/// Turns a point path into round-capped line segments for [`Frame::stroke`].
fn stroke_path(points: &[Point2], closed: bool) -> Vec<Stroke> {
    let mut strokes = Vec::with_capacity(points.len() * 2);
    let mut previous = None;
    for point in points {
        if let Some((px, py)) = previous {
            strokes.push(Stroke::Line(px, py, point.x, point.y));
        }
        previous = Some((point.x, point.y));
    }
    if closed && points.len() >= 3 {
        let first = &points[0];
        let last = &points[points.len() - 1];
        strokes.push(Stroke::Line(last.x, last.y, first.x, first.y));
    }
    strokes
}

/// Flattens a kernel curve (or straight multi-bend path) into a polyline the
/// frame strokes as segments. Control-point curves reuse the kernel's shared
/// flattening samplers so the view matches the export rasterizer. Bends and
/// control points are mutually exclusive per the `PaintCommand::Curve`
/// contract, so control branches take no bends.
fn flatten_curve(
    start: Point2,
    bends: &[Point2],
    ctrl_a: Option<Point2>,
    ctrl_b: Option<Point2>,
    end: Point2,
) -> Vec<Point2> {
    match (ctrl_a, ctrl_b) {
        (Some(a), Some(b)) => sample_cubic_bezier(start, a, b, end, 16),
        (Some(a), None) | (None, Some(a)) => sample_quadratic_bezier(start, a, end, 12),
        (None, None) => {
            let mut points = Vec::with_capacity(bends.len() + 2);
            points.push(start);
            points.extend_from_slice(bends);
            points.push(end);
            points
        }
    }
}

/// Draws anchor-positioned label lines extending downward from `at`, like the
/// kernel envelope: `at` is the top edge and centered text centers on it.
/// The plate (when set) is a light backdrop sized from the measured text.
fn paint_text(
    frame: &mut Frame<'_>,
    clip: Rect,
    at: &Point2,
    content: &str,
    size: f32,
    color: Color,
    plate: bool,
) {
    use compograph_render::{line_height, split_label_lines};
    let font = Font::ui(size);
    let metrics = frame.metrics(font);
    let step = line_height(size);
    let lines = split_label_lines(content);
    let mut widths = Vec::with_capacity(lines.len());
    let mut max_width = 0.0f32;
    for line in &lines {
        let width = if line.is_empty() {
            0.0
        } else {
            frame.measure(font, line)
        };
        widths.push(width);
        max_width = max_width.max(width);
    }
    if plate {
        let total = lines.len().max(1) as f32 * step;
        let plate_rect = Rect::new(
            at.x - max_width / 2.0 - 4.0,
            at.y - 2.0,
            max_width + 8.0,
            total + 4.0,
        );
        frame.rounded(plate_rect, 4.0, Color::hex(0xFF_FF_FF).alpha(0.9));
    }
    for (row, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let left = at.x - widths[row] / 2.0;
        let baseline = at.y + row as f32 * step + metrics.ascent;
        frame.text(font, (left, baseline), line, color, clip);
    }
}

fn fill_to_color(fill: &PaintFill, opacity: f32) -> Color {
    match fill {
        PaintFill::Solid(hex) => hex_to_color(*hex, opacity),
        PaintFill::Gradient { start, .. } => hex_to_color(*start, opacity),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_to_color_maps_rgb_with_command_opacity() {
        let solid = hex_to_color(0x112233, 1.0);
        assert_eq!(solid, Color::hex(0x112233));
        let faded = hex_to_color(0x112233, 0.0);
        assert_eq!(faded.a, 0.0);
        let half = hex_to_color(0x112233, 0.5);
        assert!((half.a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn multiline_text_stacks_downward_from_top_edge() {
        let lines = compograph_render::split_label_lines("a\n\nb");
        assert_eq!(lines.len(), 3);
        let step = compograph_render::line_height(12.0);
        let top = 10.0f32;
        let rows: Vec<f32> = (0..lines.len())
            .map(|row| top + row as f32 * step)
            .collect();
        assert_eq!(rows, vec![10.0, 25.0, 40.0]);
    }
}
