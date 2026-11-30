//! Framework-agnostic paint commands emitted from resolved plans.
//!
//! [`emit_paint`] translates headless [`ResolvedPlans`] into a flat [`PaintCommand`]
//! buffer with no UI framework types. Host adapters translate that buffer into
//! their own primitives: gpui's `PathBuilder`/`paint_quad` in
//! `compograph-host-gpui`, a CPU rasterizer elsewhere. Colors are `0xRRGGBB`
//! or `0xAARRGGBB` hex values as elsewhere in this crate; opacity travels as
//! its own field so adapters keep their own blending rules.
//!
//! Text carries anchor, size and color only: wrapping and centering use the
//! kernel's `split_label_lines`, while font selection and glyph shaping belong
//! to the host adapter. The `plate` flag asks the adapter to draw the light
//! background behind a label, sized by its own text measurement.

use compograph_types::Point2;

use crate::label_plan::{PaintedEdgeLabel, PaintedLabel};
use crate::shapes::NodeShape;
use crate::style::NodeFill;
use crate::text::LabelBackground;
use crate::view::plans::{PaintedArrow, PaintedContainer, PaintedEdge, PaintedNode, PaintedRubberBand};

/// Semantic color tokens for the graph canvas.
///
/// Defaults preserve the historical hard-coded values; `light()`/`dark()`
/// give hosts a starting point they may override per theme.
#[derive(Clone, Copy, Debug)]
pub struct GraphTokens {
    /// Fill of a compound container background.
    pub compound_fill: u32,
    /// Stroke of a compound container border.
    pub compound_border: u32,
    /// Text color of a compound container title.
    pub compound_title: u32,
    /// Fill of the rubber-band box-selection rectangle (hex carries alpha).
    pub rubber_band_fill: u32,
    /// Stroke of the rubber-band box-selection rectangle.
    pub rubber_band_stroke: u32,
}

impl GraphTokens {
    /// Light-theme defaults; identical to the historical hard-coded values.
    pub fn light() -> Self {
        Self {
            compound_fill: 0xe8eef7,
            compound_border: 0x8a93a6,
            compound_title: 0x39424e,
            rubber_band_fill: 0x4a9eff22,
            rubber_band_stroke: 0x2255aa,
        }
    }

    /// Dark-theme defaults.
    pub fn dark() -> Self {
        Self {
            compound_fill: 0x2a3038,
            compound_border: 0x5a6375,
            compound_title: 0xd8dee9,
            rubber_band_fill: 0x4a9eff22,
            rubber_band_stroke: 0x99bbff,
        }
    }
}

impl Default for GraphTokens {
    fn default() -> Self {
        Self::light()
    }
}

/// Fill of a quad or polygon, solid or linear gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaintFill {
    /// One opaque or alpha-carrying color.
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
    /// when both are `None`. Waypoint bends run between start and end in
    /// order, before the final control-point or straight segment.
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
    Triangles { polygons: Vec<Vec<Point2>>, color: u32 },
    /// Filled polygon (node bodies); stroke arrives separately as `Outline`.
    Polygon {
        points: Vec<Point2>,
        fill: PaintFill,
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
}

/// Translates resolved plans into framework-agnostic paint commands.
///
/// Draw order matches the canvas contract: containers, then edges, then
/// arrowheads, then nodes, then labels, then the rubber band.
pub fn emit_paint(plans: &ResolvedPlans, tokens: &GraphTokens, out: &mut Vec<PaintCommand>) {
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
            });
        }
    }
    for edge in &plans.edges {
        out.push(PaintCommand::Curve {
            start: edge.start,
            bends: edge.bends(),
            ctrl_a: edge.ctrl,
            ctrl_b: edge.loop_ctrls.map(|pair| pair[0]),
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
        out.push(PaintCommand::Triangles { polygons, color: tint });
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
            opacity: 1.0,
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
}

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
    let (origin, text, size, color, background) = label.label_fields();
    out.push(PaintCommand::Text {
        at: origin,
        content: text,
        size,
        color,
        plate: background != LabelBackground::None,
    });
}

/// Shared field access over node and edge label plans.
trait LabelCommandFields {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground);
}

impl LabelCommandFields for &'_ PaintedLabel {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground) {
        (
            self.origin,
            self.text.clone(),
            self.size,
            self.color,
            self.background,
        )
    }
}

impl LabelCommandFields for &'_ PaintedEdgeLabel {
    fn label_fields(&self) -> (Point2, String, f32, u32, LabelBackground) {
        (
            self.origin,
            self.text.clone(),
            self.size,
            self.color,
            self.background,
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
