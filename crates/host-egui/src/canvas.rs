use compograph_graph::NodeIndex;
use compograph_render::GraphTokens;
use compograph_render::NodeContent;
use compograph_render::commands::{
    PaintCommand, PaintFill, ResolvedPlans, emit_paint_with_content,
};
use compograph_render::convex_fill_pieces;
use compograph_render::image::{ImageCache, ImageStatus};
use compograph_render::minimap::MinimapView;
use compograph_render::text::{PaintedEdgeLabel, PaintedLabel, line_height, split_label_lines};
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
///
/// `content_of` supplies optional rich content per node; returning none
/// keeps the plain shape-and-label rendering.
pub fn paint_graph(
    painter: &egui::Painter,
    plans: &ResolvedPlans,
    images: &ImageCache,
    tokens: &GraphTokens,
    content_of: impl Fn(NodeIndex) -> Option<NodeContent>,
) {
    let mut commands = Vec::new();
    emit_paint_with_content(plans, images, tokens, content_of, &mut commands);
    for command in &commands {
        paint_command(painter, command, images);
    }
}

/// Convenience wrapper for the common case: builds tokens from the UI and
/// paints the given plans inside an egui `Ui`.
pub fn show_graph(
    ui: &mut egui::Ui,
    plans: &ResolvedPlans,
    images: &ImageCache,
    content_of: impl Fn(NodeIndex) -> Option<NodeContent>,
) {
    let tokens = crate::theme::from_ctx(ui.ctx());
    paint_graph(ui.painter(), plans, images, &tokens, content_of);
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

/// Converts a kernel `0xRRGGBB` hex into an egui color,
/// applying the command-level opacity on top.
pub fn hex_to_color(hex: u32, opacity: f32) -> egui::Color32 {
    let r = ((hex >> 16) & 0xFF) as u8;
    let g = ((hex >> 8) & 0xFF) as u8;
    let b = (hex & 0xFF) as u8;
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

fn paint_command(painter: &egui::Painter, command: &PaintCommand, images: &ImageCache) {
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
                    painter.add(egui::Shape::convex_polygon(
                        points,
                        fill,
                        egui::Stroke::NONE,
                    ));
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
                let egui_points: Vec<egui::Pos2> = piece.iter().map(to_pos).collect();
                if egui_points.len() >= 3 {
                    painter.add(egui::Shape::convex_polygon(
                        egui_points,
                        color,
                        egui::Stroke::NONE,
                    ));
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
            let Some(texture) = texture_for(painter, *key, entry.width, entry.height, pixels)
            else {
                return;
            };
            let rect = egui::Rect::from_min_size(
                egui::pos2(rect_origin.x, rect_origin.y),
                egui::vec2(rect_size.x, rect_size.y),
            );
            let clip = egui::Rect::from_min_size(
                egui::pos2(clip_origin.x, clip_origin.y),
                egui::vec2(clip_size.x, clip_size.y),
            );
            let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
            let tint = egui::Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
            painter.with_clip_rect(clip).image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                tint,
            );
        }
        PaintCommand::Text {
            at,
            content,
            size,
            color,
            plate,
            angle: _,
        } => {
            let text_color = hex_to_color(*color, 1.0);
            let font = egui::FontId::proportional(*size);
            let step = line_height(*size);
            let lines = split_label_lines(content);
            let mut max_width = 0.0f32;
            for line in &lines {
                if line.is_empty() {
                    continue;
                }
                let width = painter
                    .layout_no_wrap(line.clone(), font.clone(), text_color)
                    .size()
                    .x;
                max_width = max_width.max(width);
            }
            if *plate {
                let total = lines.len().max(1) as f32 * step;
                let plate_rect = egui::Rect::from_min_size(
                    egui::pos2(at.x - max_width / 2.0 - 4.0, at.y - 2.0),
                    egui::vec2(max_width + 8.0, total + 4.0),
                );
                painter.rect_filled(
                    plate_rect,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xE6),
                );
            }
            for (row, line) in lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let pos = egui::pos2(at.x, at.y + row as f32 * step);
                painter.text(
                    pos,
                    egui::Align2::CENTER_TOP,
                    line,
                    font.clone(),
                    text_color,
                );
            }
        }
    }
}

/// Host texture of one image key.
///
/// Texture uploads happen only when the cache reports different bytes for a
/// key; steady frames reuse the same `TextureHandle`. The handle lives in the
/// context temporary data store, so it survives frames without joining the
/// widget tree.
fn texture_for(
    painter: &egui::Painter,
    key: u64,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Option<egui::TextureHandle> {
    let context = painter.ctx();
    let id = egui::Id::unique(("compograph-image", key));
    let pointer = pixels.as_ptr() as usize;
    let cached = context.data_mut(|data| data.get_temp::<(usize, egui::TextureHandle)>(id));
    if let Some((cached_pointer, texture)) = cached
        && cached_pointer == pointer
    {
        return Some(texture);
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], pixels);
    let texture = context.load_texture(
        format!("compograph-image-{key:016x}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    context.data_mut(|data| data.insert_temp(id, (pointer, texture.clone())));
    Some(texture)
}

/// Strokes one waypointed bezier or straight segment. Bends and control
/// points are mutually exclusive per the `PaintCommand::Curve` contract,
/// so control branches take no bends.
#[allow(clippy::too_many_arguments)]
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
    fn hex_to_color_maps_rgb_with_command_opacity() {
        let solid = hex_to_color(0x112233, 1.0);
        assert_eq!(solid, egui::Color32::from_rgb(0x11, 0x22, 0x33));
        let faded = hex_to_color(0x112233, 0.0);
        assert_eq!(faded.a(), 0);
    }

    #[test]
    fn multiline_text_stacks_downward_from_top_edge() {
        let lines = split_label_lines("a\n\nb");
        assert_eq!(lines.len(), 3);
        let step = line_height(12.0);
        let top = 10.0f32;
        let rows: Vec<f32> = (0..lines.len())
            .map(|row| top + row as f32 * step)
            .collect();
        assert_eq!(rows, vec![10.0, 25.0, 40.0]);
    }
}
