use compograph_render::GraphTokens;
use compograph_render::commands::{PaintCommand, PaintFill, ResolvedPlans, emit_paint};
use compograph_render::text::{PaintedEdgeLabel, PaintedLabel};
use compograph_render::view::plans::{
    PaintedArrow, PaintedContainer, PaintedEdge, PaintedNode, PaintedRubberBand,
};
use compograph_types::Point2;

/// Paints one frame of resolved screen-pixel plans with an egui painter.
///
/// The kernel translates plans into a flat buffer of framework-agnostic
/// [`PaintCommand`]s; this module translates each command onto egui shapes.
/// Paint order follows the command buffer: containers, edges, arrowheads,
/// nodes, labels, rubber band.
pub fn paint_graph(
    painter: &egui::Painter,
    plans: &ResolvedPlans,
    tokens: &GraphTokens,
) {
    let mut commands = Vec::new();
    emit_paint(plans, tokens, &mut commands);
    for command in &commands {
        paint_command(painter, command);
    }
}

/// Convenience wrapper for the common case: builds tokens from the UI and
/// paints the given plans inside an egui `Ui`.
pub fn show_graph(ui: &mut egui::Ui, plans: &ResolvedPlans) {
    let tokens = crate::theme::from_ctx(ui.ctx());
    paint_graph(ui.painter(), plans, &tokens);
}

/// Builds the resolved-plan container for one frame from its parts. The
/// element owns no layout or style state: callers pass fully resolved screen
/// pixel plans, which are translated into paint commands and then painted.
#[allow(clippy::too_many_arguments)]
pub fn resolve_plans(
    containers: Vec<PaintedContainer>,
    nodes: Vec<PaintedNode>,
    edges: Vec<PaintedEdge>,
    arrows: Vec<PaintedArrow>,
    labels: Vec<PaintedLabel>,
    edge_labels: Vec<PaintedEdgeLabel>,
    rubber_band: Option<PaintedRubberBand>,
) -> ResolvedPlans {
    ResolvedPlans {
        containers,
        nodes,
        edges,
        arrows,
        labels,
        edge_labels,
        rubber_band,
    }
}

/// Converts a kernel `0xRRGGBB` or `0xAARRGGBB` hex into an egui color,
/// applying the command-level opacity on top.
pub fn hex_to_color(hex: u32, opacity: f32) -> egui::Color32 {
    let (r, g, b, a) = if hex > 0x00FF_FFFF {
        (
            ((hex >> 16) & 0xFF) as u8,
            ((hex >> 8) & 0xFF) as u8,
            (hex & 0xFF) as u8,
            ((hex >> 24) & 0xFF) as u8,
        )
    } else {
        (
            ((hex >> 16) & 0xFF) as u8,
            ((hex >> 8) & 0xFF) as u8,
            (hex & 0xFF) as u8,
            0xFF,
        )
    };
    let alpha = ((f32::from(a) / 255.0) * opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

fn paint_command(painter: &egui::Painter, command: &PaintCommand) {
    match command {
        PaintCommand::Quad {
            rect_origin,
            rect_size,
            fill,
            radius,
            opacity,
        } => {
            let rect = egui::Rect::from_min_size(
                egui::pos2(rect_origin.x, rect_origin.y),
                egui::vec2(rect_size.x, rect_size.y),
            );
            let color = fill_to_color(fill, *opacity);
            painter.rect_filled(rect, *radius, color);
        }
        PaintCommand::Outline {
            points,
            width,
            color,
            opacity,
            closed,
        } => {
            let egui_points: Vec<egui::Pos2> = points.iter().map(to_pos).collect();
            if egui_points.len() < 2 {
                return;
            }
            let stroke = egui::Stroke::new(*width, hex_to_color(*color, *opacity));
            if *closed {
                painter.add(egui::Shape::closed_line(egui_points, stroke));
            } else {
                painter.line(egui_points, stroke);
            }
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
        } => paint_curve(
            painter,
            *start,
            bends,
            *ctrl_a,
            *ctrl_b,
            *end,
            *width,
            hex_to_color(*color, *opacity),
        ),
        PaintCommand::Triangles { polygons, color } => {
            let fill = hex_to_color(*color, 1.0);
            for corners in polygons {
                let points: Vec<egui::Pos2> = corners.iter().map(to_pos).collect();
                if points.len() >= 3 {
                    painter.add(egui::Shape::convex_polygon(points, fill, egui::Stroke::NONE));
                }
            }
        }
        PaintCommand::Polygon {
            points,
            fill,
            opacity,
        } => {
            let egui_points: Vec<egui::Pos2> = points.iter().map(to_pos).collect();
            if egui_points.len() >= 3 {
                painter.add(egui::Shape::convex_polygon(
                    egui_points,
                    fill_to_color(fill, *opacity),
                    egui::Stroke::NONE,
                ));
            }
        }
        PaintCommand::Text {
            at,
            content,
            size,
            color,
            plate,
        } => {
            let position = to_pos(at);
            let text_color = hex_to_color(*color, 1.0);
            let font = egui::FontId::proportional(*size);
            if *plate {
                let galley =
                    painter.layout_no_wrap(content.clone(), font.clone(), text_color);
                let plate_rect = egui::Align2::CENTER_CENTER
                    .anchor_size(position, galley.size() + egui::vec2(8.0, 4.0));
                painter.rect_filled(
                    plate_rect,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xE6),
                );
            }
            painter.text(
                position,
                egui::Align2::CENTER_CENTER,
                content,
                font,
                text_color,
            );
        }
    }
}

fn paint_curve(
    painter: &egui::Painter,
    start: Point2,
    bends: &[Point2],
    ctrl_a: Option<Point2>,
    ctrl_b: Option<Point2>,
    end: Point2,
    width: f32,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(width, color);
    match (ctrl_a, ctrl_b) {
        (Some(a), Some(b)) => {
            painter.add(egui::Shape::CubicBezier(
                egui::epaint::CubicBezierShape::from_points_stroke(
                    [to_pos(&start), to_pos(&a), to_pos(&b), to_pos(&end)],
                    false,
                    egui::Color32::TRANSPARENT,
                    stroke,
                ),
            ));
            let _ = bends;
        }
        (Some(a), None) | (None, Some(a)) => {
            painter.add(egui::Shape::QuadraticBezier(
                egui::epaint::QuadraticBezierShape::from_points_stroke(
                    [to_pos(&start), to_pos(&a), to_pos(&end)],
                    false,
                    egui::Color32::TRANSPARENT,
                    stroke,
                ),
            ));
            let _ = bends;
        }
        (None, None) => {
            let mut points = Vec::with_capacity(bends.len() + 2);
            points.push(to_pos(&start));
            points.extend(bends.iter().map(to_pos));
            points.push(to_pos(&end));
            if points.len() >= 2 {
                painter.line(points, stroke);
            }
        }
    }
}

fn fill_to_color(fill: &PaintFill, opacity: f32) -> egui::Color32 {
    match fill {
        PaintFill::Solid(hex) => hex_to_color(*hex, opacity),
        PaintFill::Gradient { start, .. } => hex_to_color(*start, opacity),
    }
}

fn to_pos(point: &Point2) -> egui::Pos2 {
    egui::pos2(point.x, point.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_to_color_maps_rgb_and_argb() {
        let solid = hex_to_color(0x112233, 1.0);
        assert_eq!(solid, egui::Color32::from_rgb(0x11, 0x22, 0x33));
        let translucent = hex_to_color(0x80112233, 1.0);
        assert_eq!(
            translucent,
            egui::Color32::from_rgba_unmultiplied(0x11, 0x22, 0x33, 0x80)
        );
        let faded = hex_to_color(0x112233, 0.0);
        assert_eq!(faded.a(), 0);
    }
}
