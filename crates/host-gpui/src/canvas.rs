//! Immediate-mode canvas element that draws the graph as paint commands.
//!
//! The kernel part of the pipeline is [`emit_paint`]: it turns resolved plans
//! into a flat buffer of framework-agnostic [`PaintCommand`]s. This module is
//! the gpui half of the seam: it owns the element and translates each command
//! into `paint_quad`/`paint_path`/text-system calls. A different host adapter
//! can translate the same buffer onto its own primitives.
//!
//! Paint order follows the command buffer: containers, edges, arrowheads,
//! nodes, labels, rubber band.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use compograph_graph::NodeIndex;
use compograph_types::Point2;
use gpui::{
    App, Background, Bounds, Corners, Font, Hsla, IntoElement, Pixels, RenderImage, Rgba,
    SharedString, TextAlign, TextRun, Window, canvas, fill, linear_color_stop, linear_gradient,
    rgb,
};

use compograph_render::GraphTokens;
use compograph_render::NodeContent;
use compograph_render::commands::{
    PaintCommand, PaintFill, ResolvedPlans, emit_paint_with_content,
};
use compograph_render::image::{ImageCache, ImageStatus};
use compograph_render::minimap::MinimapView;
use compograph_render::text::{PaintedEdgeLabel, PaintedLabel};
use compograph_render::view::plans::{
    PaintedArrow, PaintedContainer, PaintedEdge, PaintedNode, PaintedRubberBand,
};

/// Canvas element painting edges under arrows under nodes under labels.
///
/// The element owns no layout or style state: callers pass fully resolved
/// screen pixel plans, the decoded image cache and theme tokens, which are
/// first translated into paint commands and then painted. Labels are shaped
/// through the window text system and centered on their anchor; edge labels
/// paint above node labels so weight text stays readable on dense bundles.
/// The closure receives owned commands and native textures so the element
/// stays `'static`.
///
/// `content_of` supplies optional rich content per node; returning none
/// keeps the plain shape-and-label rendering.
#[allow(clippy::too_many_arguments)]
pub fn graph_view(
    containers: Vec<PaintedContainer>,
    nodes: Vec<PaintedNode>,
    edges: Vec<PaintedEdge>,
    arrows: Vec<PaintedArrow>,
    labels: Vec<PaintedLabel>,
    edge_labels: Vec<PaintedEdgeLabel>,
    rubber_band: Option<PaintedRubberBand>,
    images: &ImageCache,
    tokens: &GraphTokens,
    content_of: impl Fn(NodeIndex) -> Option<NodeContent>,
    minimap: Option<MinimapView>,
) -> impl IntoElement {
    let plans = ResolvedPlans {
        containers,
        nodes,
        edges,
        arrows,
        labels,
        edge_labels,
        rubber_band,
        minimap,
    };
    let mut commands = Vec::new();
    emit_paint_with_content(&plans, images, tokens, content_of, &mut commands);
    let textures = native_images(&commands, images);
    canvas(
        |_bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {},
        move |_bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
            for command in &commands {
                paint_command(command, &textures, window, cx);
            }
        },
    )
}

// Native textures are indexed by the kernel image key. Transcoding happens
// only when the cache reports different bytes for a key, so steady frames
// reuse the same `RenderImage` handle. Entries are scoped to the paint thread
// and replaced in place when a decode changes.
thread_local! {
    static NATIVE_IMAGES: RefCell<HashMap<u64, (usize, Arc<RenderImage>)>> =
        RefCell::new(HashMap::new());
}

fn native_images(commands: &[PaintCommand], images: &ImageCache) -> HashMap<u64, Arc<RenderImage>> {
    let mut textures = HashMap::new();
    for command in commands {
        let PaintCommand::Image { key, .. } = command else {
            continue;
        };
        if textures.contains_key(key) {
            continue;
        }
        let Some(entry) = images.entry_by_key(*key) else {
            continue;
        };
        if entry.status != ImageStatus::Ready {
            continue;
        }
        let Some(pixels) = entry.pixels() else {
            continue;
        };
        if let Some(texture) = native_image(entry.key(), entry.width, entry.height, pixels) {
            textures.insert(entry.key(), texture);
        }
    }
    textures
}

fn native_image(key: u64, width: u32, height: u32, pixels: &[u8]) -> Option<Arc<RenderImage>> {
    let pointer = pixels.as_ptr() as usize;
    NATIVE_IMAGES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((cached_pointer, image)) = cache.get(&key)
            && *cached_pointer == pointer
        {
            return Some(image.clone());
        }
        let buffer = image::RgbaImage::from_raw(width, height, pixels.to_vec())?;
        let frame = image::Frame::new(buffer);
        let image = Arc::new(RenderImage::new(vec![frame]));
        cache.insert(key, (pointer, image.clone()));
        Some(image)
    })
}

/// Paints one translated command with gpui primitives.
fn paint_command(
    command: &PaintCommand,
    images: &HashMap<u64, Arc<RenderImage>>,
    window: &mut Window,
    cx: &mut App,
) {
    match command {
        PaintCommand::Quad {
            rect_origin,
            rect_size,
            fill: quad_fill,
            opacity,
            ..
        } => {
            let quad = fill(
                Bounds {
                    origin: gpui::point(gpui::px(rect_origin.x), gpui::px(rect_origin.y)),
                    size: gpui::size(gpui::px(rect_size.x), gpui::px(rect_size.y)),
                },
                paint_background(quad_fill, *opacity),
            );
            window.paint_quad(quad);
        }
        PaintCommand::Outline {
            points,
            width,
            color,
            opacity,
            closed,
        } => paint_stroke(points, *width, *color, *opacity, *closed, window),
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
            CurveGeometry {
                start: *start,
                bends,
                ctrl_a: *ctrl_a,
                ctrl_b: *ctrl_b,
                end: *end,
            },
            *width,
            *color,
            *opacity,
            window,
        ),
        PaintCommand::Triangles { polygons, color } => {
            let mut heads = gpui::PathBuilder::fill();
            for corners in polygons {
                let pixels: Vec<gpui::Point<Pixels>> =
                    corners.iter().map(|point| to_pixels(*point)).collect();
                heads.add_polygon(&pixels, true);
            }
            if let Ok(path) = heads.build() {
                window.paint_path(path, rgb(*color));
            }
        }
        PaintCommand::Polygon {
            points,
            fill,
            opacity,
        } => {
            let mut body = gpui::PathBuilder::fill();
            let pixels: Vec<gpui::Point<Pixels>> =
                points.iter().map(|point| to_pixels(*point)).collect();
            body.add_polygon(&pixels, true);
            if let Ok(path) = body.build() {
                window.paint_path(path, paint_background(fill, *opacity));
            }
        }
        PaintCommand::Image {
            key,
            rect_origin,
            rect_size,
            clip_origin,
            clip_size,
            ..
        } => {
            let Some(image) = images.get(key) else {
                return;
            };
            let clip = Bounds {
                origin: gpui::point(gpui::px(clip_origin.x), gpui::px(clip_origin.y)),
                size: gpui::size(gpui::px(clip_size.x), gpui::px(clip_size.y)),
            };
            let image_bounds = Bounds {
                origin: gpui::point(gpui::px(rect_origin.x), gpui::px(rect_origin.y)),
                size: gpui::size(gpui::px(rect_size.x), gpui::px(rect_size.y)),
            };
            let _ = window.paint_image(
                clip,
                image_bounds,
                Corners::default(),
                image.clone(),
                0,
                false,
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
            // Text rotation is carried by the command for edge labels; this
            // host keeps labels horizontal for readability and may apply the
            // angle via a transformed paint in a later pass.
            if *plate {
                paint_label_background(content, *size, *at, window, cx);
            }
            paint_text_at(content, *size, *color, *at, window, cx);
        }
    }
}

/// Strokes an open or closed polyline in paint order.
fn paint_stroke(
    points: &[Point2],
    width: f32,
    color: u32,
    opacity: f32,
    closed: bool,
    window: &mut Window,
) {
    if width <= 0.0 || points.len() < 2 {
        return;
    }
    let mut strokes = gpui::PathBuilder::stroke(gpui::px(width.max(0.5)));
    strokes.move_to(to_pixels(points[0]));
    for point in &points[1..] {
        strokes.line_to(to_pixels(*point));
    }
    if closed {
        strokes.line_to(to_pixels(points[0]));
    }
    if let Ok(path) = strokes.build() {
        window.paint_path(path, with_opacity(color, opacity));
    }
}

/// Geometry fields of a [`PaintCommand::Curve`], grouped to keep the paint
/// helper's argument count small.
struct CurveGeometry<'a> {
    start: Point2,
    bends: &'a [Point2],
    ctrl_a: Option<Point2>,
    ctrl_b: Option<Point2>,
    end: Point2,
}

/// Strokes one waypointed bezier or straight segment. Bends and control
/// points are mutually exclusive per the `PaintCommand::Curve` contract,
/// so control branches take no bends.
fn paint_curve(geometry: CurveGeometry, width: f32, color: u32, opacity: f32, window: &mut Window) {
    let CurveGeometry {
        start,
        bends,
        ctrl_a,
        ctrl_b,
        end,
    } = geometry;
    let mut strokes = gpui::PathBuilder::stroke(gpui::px(width.max(0.5)));
    strokes.move_to(to_pixels(start));
    for bend in bends {
        strokes.line_to(to_pixels(*bend));
    }
    if let (Some(a), Some(b)) = (ctrl_a, ctrl_b) {
        strokes.cubic_bezier_to(to_pixels(end), to_pixels(a), to_pixels(b));
    } else if let Some(ctrl) = ctrl_a.or(ctrl_b) {
        strokes.curve_to(to_pixels(end), to_pixels(ctrl));
    } else {
        strokes.line_to(to_pixels(end));
    }
    if let Ok(path) = strokes.build() {
        window.paint_path(path, with_opacity(color, opacity));
    }
}

fn with_opacity(tint: u32, opacity: f32) -> Rgba {
    let mut color = rgb(tint);
    color.a = opacity.clamp(0.0, 1.0);
    color
}

/// Canvas background for a paint fill.
///
/// Solid fills map to a single translucent color; gradients map to the
/// framework linear gradient with the stored angle passed through. Opacity
/// applies to both stops so translucent gradients fade uniformly.
fn paint_background(fill: &PaintFill, opacity: f32) -> Background {
    match *fill {
        PaintFill::Solid(tint) => Background::from(with_opacity(tint, opacity)),
        PaintFill::Gradient { start, end, angle } => linear_gradient(
            angle,
            linear_color_stop(with_opacity(start, opacity), 0.0),
            linear_color_stop(with_opacity(end, opacity), 1.0),
        ),
    }
}

/// Shapes label text centered on `origin` and paints it line by line.
///
/// Text is split on newlines with overlong lines hard-wrapped, and each line
/// is shaped independently with its byte length as the run length, so
/// multi-byte glyphs never slice inside a code point. Lines stack downward by
/// the line height. Failures are skipped silently so one bad label never
/// blanks the frame.
fn paint_text_at(
    text: &str,
    size: f32,
    color: u32,
    origin: Point2,
    window: &mut Window,
    cx: &mut App,
) {
    use compograph_render::text::{line_height, split_label_lines};
    let size_px = gpui::px(size.max(1.0));
    let tint: Hsla = rgb(color).into();
    let step = line_height(size);
    for (row, line) in split_label_lines(text).iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let run = TextRun {
            len: line.len(),
            font: Font::default(),
            color: tint,
            ..TextRun::default()
        };
        let shaped = window.text_system().shape_line(
            SharedString::from(line.clone()),
            size_px,
            &[run],
            None,
        );
        let width = shaped.width();
        let at = gpui::point(
            gpui::px(origin.x - f32::from(width) / 2.0),
            gpui::px(origin.y + row as f32 * step),
        );
        let _ = shaped.paint(at, size_px, TextAlign::Left, None, window, cx);
    }
}

/// Paints the light plate behind a label.
///
/// Widths come from shaped lines so the plate hugs the real glyphs; the total
/// height stacks every wrapped line. Rounded backgrounds currently fall back
/// to a rectangle until a rounded primitive lands.
fn paint_label_background(
    text: &str,
    size: f32,
    origin: Point2,
    window: &mut Window,
    _cx: &mut App,
) {
    use compograph_render::text::{
        LABEL_BACKGROUND_FILL, LABEL_BACKGROUND_PAD, line_height, split_label_lines,
    };
    let size_px = gpui::px(size.max(1.0));
    let step = line_height(size);
    let lines = split_label_lines(text);
    let mut max_width = 0.0f32;
    for line in &lines {
        if line.is_empty() {
            continue;
        }
        let run = TextRun {
            len: line.len(),
            font: Font::default(),
            color: rgb(LABEL_BACKGROUND_FILL).into(),
            ..TextRun::default()
        };
        let shaped = window.text_system().shape_line(
            SharedString::from(line.clone()),
            size_px,
            &[run],
            None,
        );
        max_width = max_width.max(f32::from(shaped.width()));
    }
    if max_width <= 0.0 {
        max_width = size.max(1.0) * 0.6;
    }
    let total = lines.len().max(1) as f32 * step;
    let pad = LABEL_BACKGROUND_PAD;
    let quad = fill(
        Bounds {
            origin: gpui::point(
                gpui::px(origin.x - max_width / 2.0 - pad),
                gpui::px(origin.y - pad),
            ),
            size: gpui::size(gpui::px(max_width + pad * 2.0), gpui::px(total + pad * 2.0)),
        },
        rgb(LABEL_BACKGROUND_FILL),
    );
    window.paint_quad(quad);
}

fn to_pixels(point: Point2) -> gpui::Point<Pixels> {
    gpui::point(gpui::px(point.x), gpui::px(point.y))
}
