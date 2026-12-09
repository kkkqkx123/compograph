//! Framework-agnostic paint commands emitted from resolved plans.
//!
//! [`emit_paint`] translates headless [`ResolvedPlans`] into a flat [`PaintCommand`]
//! buffer with no UI framework types. Host adapters translate that buffer into
//! their own primitives: the canvas element in `compograph-host-gpui`,
//! the software rasterizer in `raster.rs`. Colors are `0xRRGGBB` hex values;
//! opacity travels as its own field so adapters keep their own blending rules.
//!
//! Text carries anchor, size and color only: wrapping and centering use the
//! kernel's `split_label_lines`, while font selection and glyph shaping belong
//! to the host adapter. The `plate` flag asks the adapter to draw the light
//! background behind a label, sized by its own text measurement.

use compograph_graph::NodeIndex;
use compograph_types::Point2;

use crate::appearance::{GraphTokens, NodeContent};
use crate::image::{ImageCache, ImageStatus, fit_rect, image_key, node_bounds};
use crate::label_plan::{PaintedEdgeLabel, PaintedLabel};
use crate::minimap::{MinimapView, emit_minimap};
use crate::shapes::NodeShape;
use crate::style::NodeFill;
use crate::text::LabelBackground;
use crate::view::plans::{
    PaintedArrow, PaintedContainer, PaintedEdge, PaintedNode, PaintedRubberBand,
};

// Semantic color tokens for the graph canvas live on
// [`crate::appearance::GraphTokens`].

/// Fill of a quad or polygon, solid or linear gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaintFill {
    /// One `0xRRGGBB` color; translucency travels via the command opacity.
    Solid(u32),
    /// Two stops with an angle in degrees, matching the gradient model of
    /// [`NodeFill`].
    Gradient { start: u32, end: u32, angle: f32 },
}

/// One framework-agnostic drawing instruction.
#[derive(Clone, Debug)]
pub enum PaintCommand {
    /// Axis-aligned rectangle, optionally rounded.
    Quad {
        rect_origin: Point2,
        rect_size: Point2,
        fill: PaintFill,
        radius: f32,
        opacity: f32,
    },
    /// Stroke through `points` in order; closed outlines return to the start.
    Outline {
        points: Vec<Point2>,
        width: f32,
        color: u32,
        opacity: f32,
        closed: bool,
    },
    /// Bezier segment with one or two control points, or a straight stroke
    /// when both are `None`. Bends and control points are mutually exclusive:
    /// waypoint routes carry bends with no controls, curved edges carry one
    /// control with no bends, self loops carry two controls with no bends.
    Curve {
        start: Point2,
        bends: Vec<Point2>,
        ctrl_a: Option<Point2>,
        ctrl_b: Option<Point2>,
        end: Point2,
        width: f32,
        color: u32,
        opacity: f32,
    },
    /// Filled polygons sharing one color; adapters may batch them freely.
    Triangles {
        polygons: Vec<Vec<Point2>>,
        color: u32,
    },
    /// Filled polygon (node bodies); stroke arrives separately as `Outline`.
    ///
    /// Star and Vee vertices may be concave. Hosts whose fill primitive only
    /// handles convex shapes submit each piece from
    /// [`crate::shapes::convex_fill_pieces`] separately.
    Polygon {
        points: Vec<Point2>,
        fill: PaintFill,
        opacity: f32,
    },
    /// Node background image at its resolved fit rectangle.
    ///
    /// The key addresses decoded bytes owned by the kernel [`ImageCache`];
    /// hosts keep their own native texture indexed by the same key. The
    /// kernel bakes the fit mode into the rectangle, so hosts draw it as is.
    /// The clip rectangle is the square node body: cover images are larger
    /// than it and must be cropped there. Opacity is a multiplier on the
    /// image alpha; hosts whose primitive has no alpha input draw the image
    /// opaque.
    Image {
        key: u64,
        rect_origin: Point2,
        rect_size: Point2,
        clip_origin: Point2,
        clip_size: Point2,
        opacity: f32,
    },
    /// Anchor-positioned single text block; alignment and fonts are the
    /// adapter's job.
    Text {
        at: Point2,
        content: String,
        size: f32,
        color: u32,
        /// Draw the light background plate behind the text.
        plate: bool,
        /// Clockwise rotation in radians around the anchor. Hosts that cannot
        /// rotate text may draw horizontally; `0.0` is the default for all
        /// node labels and plain text.
        angle: f32,
    },
}

/// Fully resolved screen-pixel plans for one frame.
#[derive(Clone, Debug, Default)]
pub struct ResolvedPlans {
    pub containers: Vec<PaintedContainer>,
    pub nodes: Vec<PaintedNode>,
    pub edges: Vec<PaintedEdge>,
    pub arrows: Vec<PaintedArrow>,
    pub labels: Vec<PaintedLabel>,
    pub edge_labels: Vec<PaintedEdgeLabel>,
    pub rubber_band: Option<PaintedRubberBand>,
    /// Optional overview map painted last so it stays visible.
    pub minimap: Option<MinimapView>,
}

/// Translates resolved plans into framework-agnostic paint commands.
///
/// Draw order matches the canvas contract: containers, then edges, then
/// arrowheads, then nodes, then labels, then the rubber band, with the
/// minimap overview last so it stays visible. Images are
/// emitted only for square nodes whose decoded pixels are ready; every other
/// case keeps the solid fill and emits nothing extra.
pub fn emit_paint(
    plans: &ResolvedPlans,
    images: &ImageCache,
    tokens: &GraphTokens,
    out: &mut Vec<PaintCommand>,
) {
    emit_paint_with_content(plans, images, tokens, |_| None::<NodeContent>, out)
}

/// Like [`emit_paint`], but draws optional rich content inside each node.
///
/// `content_of` is queried per painted node; returning `None` keeps the plain
/// rendering, so hosts opt into rich nodes without changing the plans.
pub fn emit_paint_with_content(
    plans: &ResolvedPlans,
    images: &ImageCache,
    tokens: &GraphTokens,
    content_of: impl Fn(NodeIndex) -> Option<NodeContent>,
    out: &mut Vec<PaintCommand>,
) {
    for container in &plans.containers {
        out.push(PaintCommand::Quad {
            rect_origin: container.rect.origin,
            rect_size: Point2::new(container.rect.size.x, container.rect.size.y),
            fill: PaintFill::Solid(tokens.compound_fill),
            radius: 0.0,
            opacity: 1.0,
        });
        let far_x = container.rect.origin.x + container.rect.size.x;
        let far_y = container.rect.origin.y + container.rect.size.y;
        out.push(PaintCommand::Outline {
            points: vec![
                container.rect.origin,
                Point2::new(far_x, container.rect.origin.y),
                Point2::new(far_x, far_y),
                Point2::new(container.rect.origin.x, far_y),
            ],
            width: 1.5,
            color: tokens.compound_border,
            opacity: 1.0,
            closed: true,
        });
        if !container.title.is_empty() {
            out.push(PaintCommand::Text {
                at: Point2::new(
                    container.rect.origin.x + container.rect.size.x / 2.0,
                    container.rect.origin.y + 4.0,
                ),
                content: container.title.clone(),
                size: 12.0,
                color: tokens.compound_title,
                plate: false,
                angle: 0.0,
            });
        }
    }
    for edge in &plans.edges {
        debug_assert!(
            edge.bends.is_empty() || (edge.ctrl.is_none() && edge.loop_ctrls.is_none()),
            "bends and bezier controls are mutually exclusive",
        );
        if let Some(dash) = edge.dash {
            // Dashed shafts expand into solid runs here so hosts keep a
            // single curve primitive; arrowheads still emit once per edge.
            for (start, end) in compograph_geometry::dash_runs(&edge.flattened(), dash.on, dash.off)
            {
                out.push(PaintCommand::Curve {
                    start,
                    bends: Vec::new(),
                    ctrl_a: None,
                    ctrl_b: None,
                    end,
                    width: edge.width.max(0.5),
                    color: edge.tint,
                    opacity: edge.opacity,
                });
            }
            continue;
        }
        let (ctrl_a, ctrl_b) = match edge.loop_ctrls {
            Some([first, second]) => (Some(first), Some(second)),
            None => (edge.ctrl, None),
        };
        out.push(PaintCommand::Curve {
            start: edge.start,
            bends: edge.bends(),
            ctrl_a,
            ctrl_b,
            end: edge.end,
            width: edge.width.max(0.5),
            color: edge.tint,
            opacity: edge.opacity,
        });
    }
    let mut by_tint: std::collections::BTreeMap<u32, Vec<Vec<Point2>>> = Default::default();
    for arrow in &plans.arrows {
        by_tint
            .entry(arrow.tint)
            .or_default()
            .push(arrow.points.clone());
    }
    for (tint, polygons) in by_tint {
        out.push(PaintCommand::Triangles {
            polygons,
            color: tint,
        });
    }
    for node in &plans.nodes {
        let fill = node_fill(&node.fill);
        match node.shape {
            NodeShape::Square => {
                out.push(PaintCommand::Quad {
                    rect_origin: node.origin,
                    rect_size: Point2::new(node.side, node.side),
                    fill,
                    radius: 0.0,
                    opacity: node.opacity,
                });
                push_node_image(node, images, out);
                out.push(PaintCommand::Outline {
                    points: square_loop(node.origin, node.side),
                    width: node.stroke_width,
                    color: node.stroke,
                    opacity: node.opacity,
                    closed: true,
                });
            }
            _ => {
                out.push(PaintCommand::Polygon {
                    points: node.points.clone(),
                    fill,
                    opacity: node.opacity,
                });
                out.push(PaintCommand::Outline {
                    points: node.points.clone(),
                    width: node.stroke_width,
                    color: node.stroke,
                    opacity: node.opacity,
                    closed: true,
                });
            }
        }
        if let Some(content) = content_of(node.id) {
            push_node_content(node, &content, tokens, out);
        }
    }
    for label in &plans.labels {
        push_label_command(label, out);
    }
    for label in &plans.edge_labels {
        push_label_command(label, out);
    }
    if let Some(band) = &plans.rubber_band {
        out.push(PaintCommand::Quad {
            rect_origin: band.origin,
            rect_size: Point2::new(band.size.x, band.size.y),
            fill: PaintFill::Solid(tokens.rubber_band_fill),
            radius: 0.0,
            opacity: RUBBER_BAND_FILL_OPACITY,
        });
        let far_x = band.origin.x + band.size.x;
        let far_y = band.origin.y + band.size.y;
        out.push(PaintCommand::Outline {
            points: vec![
                band.origin,
                Point2::new(far_x, band.origin.y),
                Point2::new(far_x, far_y),
                Point2::new(band.origin.x, far_y),
            ],
            width: 1.0,
            color: tokens.rubber_band_stroke,
            opacity: 1.0,
            closed: true,
        });
    }
    if let Some(minimap) = &plans.minimap {
        emit_minimap(minimap, tokens, out);
    }
}

/// Emits optional rich content inside a node body.
///
/// Layout is centered on the node: the icon sits just above the center, the
/// subtitle just below it, and the badge hugs the top-right corner tinted by
/// its execution tone. Empty fields emit nothing.
fn push_node_content(
    node: &PaintedNode,
    content: &NodeContent,
    tokens: &GraphTokens,
    out: &mut Vec<PaintCommand>,
) {
    if content.is_empty() {
        return;
    }
    let cx = node.origin.x + node.side / 2.0;
    let cy = node.origin.y + node.side / 2.0;
    let icon_size = (node.side * 0.32).max(6.0);
    let sub_size = (node.side * 0.16).max(5.0);
    let badge_size = (node.side * 0.16).max(5.0);
    if let Some(icon) = &content.icon {
        out.push(PaintCommand::Text {
            at: Point2::new(cx, cy - icon_size * 0.35),
            content: icon.clone(),
            size: icon_size,
            color: tokens.node_stroke,
            plate: false,
            angle: 0.0,
        });
    }
    if let Some(subtitle) = &content.subtitle {
        out.push(PaintCommand::Text {
            at: Point2::new(cx, cy + node.side * 0.22),
            content: subtitle.clone(),
            size: sub_size,
            color: tokens.node_stroke,
            plate: false,
            angle: 0.0,
        });
    }
    if let Some(badge) = &content.badge {
        let color = content
            .badge_tone
            .map(|tone| tokens.status_color(tone))
            .unwrap_or(tokens.node_stroke);
        out.push(PaintCommand::Text {
            at: Point2::new(
                node.origin.x + node.side - badge_size * 0.5,
                node.origin.y + badge_size,
            ),
            content: badge.clone(),
            size: badge_size,
            color,
            plate: false,
            angle: 0.0,
        });
    }
}

/// Emits the background image of a square node when the cache holds its
/// decoded pixels. Missing, pending and failed entries stay with the solid
/// fill that was already emitted, so no placeholder or error reaches hosts.
fn push_node_image(node: &PaintedNode, images: &ImageCache, out: &mut Vec<PaintCommand>) {
    let Some(spec) = &node.image else {
        return;
    };
    let Some(entry) = images.get(&spec.path) else {
        return;
    };
    if entry.status != ImageStatus::Ready || entry.pixels().is_none() {
        return;
    }
    let bounds = node_bounds(node.origin, node.side);
    let image_rect = fit_rect(bounds, entry.width, entry.height, spec.fit);
    out.push(PaintCommand::Image {
        key: image_key(&spec.path),
        rect_origin: image_rect.origin,
        rect_size: Point2::new(image_rect.size.x, image_rect.size.y),
        clip_origin: bounds.origin,
        clip_size: Point2::new(bounds.size.x, bounds.size.y),
        opacity: node.opacity,
    });
}

/// Opacity of the rubber-band fill quad; the token carries `0xRRGGBB` only.
const RUBBER_BAND_FILL_OPACITY: f32 = 34.0 / 255.0;

fn node_fill(fill: &NodeFill) -> PaintFill {
    if fill.is_solid() {
        PaintFill::Solid(fill.start)
    } else {
        PaintFill::Gradient {
            start: fill.start,
            end: fill.end,
            angle: fill.angle(),
        }
    }
}

/// Node and edge labels share one command shape even though their plan
/// types differ; the fields the command reads are the same.
fn push_label_command<'a, Label>(label: &'a Label, out: &mut Vec<PaintCommand>)
where
    &'a Label: LabelCommandFields,
{
    let (origin, text, size, color, background, angle) = label.label_fields();
    out.push(PaintCommand::Text {
        at: origin,
        content: text,
        size,
        color,
        plate: background != LabelBackground::None,
        angle,
    });
}

/// Shared field access over node and edge label plans.
trait LabelCommandFields {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground, f32);
}

impl LabelCommandFields for &'_ PaintedLabel {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground, f32) {
        (
            self.origin,
            self.text.clone(),
            self.size,
            self.color,
            self.background,
            0.0,
        )
    }
}

impl LabelCommandFields for &'_ PaintedEdgeLabel {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground, f32) {
        (
            self.origin,
            self.text.clone(),
            self.size,
            self.color,
            self.background,
            self.rotation,
        )
    }
}

fn square_loop(origin: Point2, side: f32) -> Vec<Point2> {
    vec![
        origin,
        Point2::new(origin.x + side, origin.y),
        Point2::new(origin.x + side, origin.y + side),
        Point2::new(origin.x, origin.y + side),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::NodeImage;
    use crate::view::plans::PaintedRubberBand;
    use compograph_graph::NodeIndex;
    use compograph_types::Vec2;

    use crate::arrows::ArrowKind;
    use crate::view::PaintedEdge;

    fn loop_edge() -> PaintedEdge {
        PaintedEdge {
            source: NodeIndex::new(0),
            target: NodeIndex::new(0),
            start: Point2::ZERO,
            end: Point2::ZERO,
            ctrl: None,
            loop_ctrls: Some([Point2::new(1.0, 2.0), Point2::new(3.0, 4.0)]),
            bends: Vec::new(),
            aggregated: false,
            tint: 0x112233,
            width: 1.0,
            opacity: 1.0,
            arrow: ArrowKind::Triangle,
            arrow_scale: 1.0,
            dash: None,
        }
    }

    #[test]
    fn self_loop_emits_cubic_with_both_controls() {
        let plans = ResolvedPlans {
            edges: vec![loop_edge()],
            ..ResolvedPlans::default()
        };
        let mut out = Vec::new();
        emit_paint(&plans, &ImageCache::new(), &GraphTokens::light(), &mut out);
        assert_eq!(out.len(), 1);
        match &out[0] {
            PaintCommand::Curve { ctrl_a, ctrl_b, .. } => {
                assert_eq!(*ctrl_a, Some(Point2::new(1.0, 2.0)));
                assert_eq!(*ctrl_b, Some(Point2::new(3.0, 4.0)));
            }
            other => panic!("expected curve, got {other:?}"),
        }
    }

    fn square_node(image: Option<NodeImage>) -> PaintedNode {
        PaintedNode {
            id: NodeIndex::new(0),
            origin: Point2::new(10.0, 20.0),
            side: 24.0,
            fill: crate::style::NodeFill::solid(0xFF0000),
            stroke: 0x000000,
            stroke_width: 1.0,
            opacity: 0.5,
            shape: crate::shapes::NodeShape::Square,
            points: Vec::new(),
            image,
        }
    }

    fn ready_cache(path: &str, width: u32, height: u32) -> ImageCache {
        let mut cache = ImageCache::new();
        assert!(cache.request(&NodeImage::new(path, crate::image::ImageFit::Contain)));
        let pixels = std::sync::Arc::from(vec![0u8; (width * height * 4) as usize]);
        assert!(cache.resolve(path, width, height, pixels));
        cache
    }

    #[test]
    fn ready_square_image_emits_between_fill_and_stroke() {
        let path = "/tmp/node.png";
        let image = NodeImage::new(path, crate::image::ImageFit::Contain);
        let plans = ResolvedPlans {
            nodes: vec![square_node(Some(image))],
            ..ResolvedPlans::default()
        };
        let cache = ready_cache(path, 40, 20);
        let mut out = Vec::new();
        emit_paint(&plans, &cache, &GraphTokens::light(), &mut out);
        assert!(matches!(&out[0], PaintCommand::Quad { .. }));
        match &out[1] {
            PaintCommand::Image {
                key,
                rect_origin,
                rect_size,
                clip_origin,
                clip_size,
                opacity,
            } => {
                assert_eq!(*key, image_key(path));
                assert_eq!(*rect_origin, Point2::new(10.0, 26.0));
                assert_eq!(*rect_size, Point2::new(24.0, 12.0));
                assert_eq!(*clip_origin, Point2::new(10.0, 20.0));
                assert_eq!(*clip_size, Point2::new(24.0, 24.0));
                assert!((*opacity - 0.5).abs() < 1e-6);
            }
            other => panic!("expected image, got {other:?}"),
        }
        assert!(matches!(&out[2], PaintCommand::Outline { .. }));
    }

    #[test]
    fn image_is_skipped_when_missing_pending_failed_or_non_square() {
        let path = "/tmp/node.png";
        let spec = NodeImage::new(path, crate::image::ImageFit::Cover);
        let emit = |node: PaintedNode, cache: &ImageCache| {
            let plans = ResolvedPlans {
                nodes: vec![node],
                ..ResolvedPlans::default()
            };
            let mut out = Vec::new();
            emit_paint(&plans, cache, &GraphTokens::light(), &mut out);
            out
        };
        let empty = ImageCache::new();
        assert!(
            !emit(square_node(Some(spec.clone())), &empty)
                .iter()
                .any(is_image)
        );

        let mut pending = ImageCache::new();
        assert!(pending.request(&spec));
        assert!(
            !emit(square_node(Some(spec.clone())), &pending)
                .iter()
                .any(is_image)
        );

        let mut failed = ImageCache::new();
        assert!(failed.request(&spec));
        assert!(failed.fail(path, "missing file"));
        assert!(
            !emit(square_node(Some(spec.clone())), &failed)
                .iter()
                .any(is_image)
        );

        let mut shaped = square_node(Some(spec));
        shaped.shape = crate::shapes::NodeShape::Circle;
        shaped.points = vec![
            Point2::new(10.0, 20.0),
            Point2::new(34.0, 20.0),
            Point2::new(22.0, 44.0),
        ];
        assert!(
            !emit(shaped, &ready_cache(path, 40, 20))
                .iter()
                .any(is_image)
        );
        assert!(
            !emit(square_node(None), &ready_cache(path, 40, 20))
                .iter()
                .any(is_image)
        );
    }

    fn is_image(command: &PaintCommand) -> bool {
        matches!(command, PaintCommand::Image { .. })
    }

    #[test]
    fn rich_node_content_emits_icon_subtitle_and_tinted_badge() {
        use crate::appearance::ExecutionTone;

        let plans = ResolvedPlans {
            nodes: vec![square_node(None)],
            ..ResolvedPlans::default()
        };
        let content = NodeContent {
            icon: Some("LLM".into()),
            subtitle: Some("gpt-x".into()),
            badge: Some("RUN".into()),
            badge_tone: Some(ExecutionTone::Running),
        };
        let mut out = Vec::new();
        emit_paint_with_content(
            &plans,
            &ImageCache::new(),
            &GraphTokens::light(),
            |_| Some(content.clone()),
            &mut out,
        );
        let texts: Vec<&PaintCommand> = out
            .iter()
            .filter(|command| matches!(command, PaintCommand::Text { .. }))
            .collect();
        assert_eq!(texts.len(), 3, "icon, subtitle and badge");
        if let PaintCommand::Text { content, color, .. } = texts[2] {
            assert_eq!(content, "RUN");
            assert_eq!(*color, GraphTokens::light().status_running);
        } else {
            panic!("expected text command");
        }
    }

    #[test]
    fn plain_emit_paint_draws_no_rich_content() {
        let plans = ResolvedPlans {
            nodes: vec![square_node(None)],
            ..ResolvedPlans::default()
        };
        let mut out = Vec::new();
        emit_paint(&plans, &ImageCache::new(), &GraphTokens::light(), &mut out);
        assert!(!out.iter().any(|command| matches!(command, PaintCommand::Text { .. })));
    }

    #[test]
    fn rubber_band_fill_uses_constant_opacity() {
        let plans = ResolvedPlans {
            rubber_band: Some(PaintedRubberBand {
                origin: Point2::ZERO,
                size: Vec2::new(10.0, 10.0),
            }),
            ..ResolvedPlans::default()
        };
        let mut out = Vec::new();
        emit_paint(&plans, &ImageCache::new(), &GraphTokens::light(), &mut out);
        match &out[0] {
            PaintCommand::Quad { fill, opacity, .. } => {
                assert_eq!(*fill, PaintFill::Solid(0x4a9eff));
                assert!((*opacity - 34.0 / 255.0).abs() < 1e-6);
            }
            other => panic!("expected quad, got {other:?}"),
        }
    }

    #[test]
    fn dashed_edge_expands_into_solid_runs() {
        let mut edge = loop_edge();
        edge.start = Point2::new(0.0, 0.0);
        edge.end = Point2::new(20.0, 0.0);
        edge.loop_ctrls = None;
        edge.dash = Some(crate::style::EdgeDash::new(6.0, 4.0));
        let plans = ResolvedPlans {
            edges: vec![edge],
            ..ResolvedPlans::default()
        };
        let mut out = Vec::new();
        emit_paint(&plans, &ImageCache::new(), &GraphTokens::light(), &mut out);
        assert_eq!(out.len(), 2);
        for command in &out {
            match command {
                PaintCommand::Curve {
                    bends,
                    ctrl_a,
                    ctrl_b,
                    ..
                } => {
                    assert!(bends.is_empty());
                    assert_eq!(*ctrl_a, None);
                    assert_eq!(*ctrl_b, None);
                }
                other => panic!("expected curve, got {other:?}"),
            }
        }
    }

    #[test]
    fn dashed_edge_keeps_a_single_arrowhead() {
        let mut edge = loop_edge();
        edge.start = Point2::new(0.0, 0.0);
        edge.end = Point2::new(20.0, 0.0);
        edge.loop_ctrls = None;
        edge.dash = Some(crate::style::EdgeDash::new(6.0, 4.0));
        let arrows = crate::view::paint_arrows_for_level(
            std::slice::from_ref(&edge),
            crate::lod::DetailLevel::Full,
        );
        assert_eq!(arrows.len(), 1);
    }

    #[test]
    fn minimap_appends_background_and_frame_last() {
        use crate::minimap::build_minimap;
        use compograph_graph::Positions;
        use compograph_types::{Rect, Vec2};

        let mut positions = Positions::new();
        positions.insert(NodeIndex::new(0), Point2::new(0.0, 0.0));
        let camera = crate::camera::Camera::new(Point2::ZERO, 1.0);
        let panel = Rect::new(Point2::new(600.0, 10.0), Vec2::new(120.0, 90.0));
        let view = build_minimap(
            &positions,
            &camera,
            Vec2::new(800.0, 600.0),
            panel,
            24.0,
            4.0,
        );
        let plans = ResolvedPlans {
            minimap: Some(view),
            ..ResolvedPlans::default()
        };
        let mut out = Vec::new();
        emit_paint(&plans, &ImageCache::new(), &GraphTokens::light(), &mut out);
        assert!(out.len() >= 2);
        assert!(matches!(out.last(), Some(PaintCommand::Outline { .. })));
    }
}
