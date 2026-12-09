//! Resolved element appearance, partial patches and shared defaults.

use crate::arrows::ArrowKind;
use crate::fill::{HOVER_NODE_FILL, NodeFill, SELECTED_NODE_FILL};
use crate::image::NodeImage;
use crate::shapes::NodeShape;
use crate::text::LabelStyle;

/// Outline of nodes carrying no mapping or bypass.
pub const DEFAULT_NODE_STROKE: u32 = 0x2c5f9e;

/// Stroke of edges carrying no mapping or bypass.
pub const DEFAULT_EDGE_TINT: u32 = 0x8a93a6;

/// Tint applied through the bypass to highlighted edges.
pub const HIGHLIGHT_EDGE_TINT: u32 = 0xff9f2e;

/// Resolved appearance of one node.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeStyle {
    pub fill: NodeFill,
    pub stroke: u32,
    pub stroke_width: f32,
    pub opacity: f32,
    pub label_size: f32,
    pub scale: f32,
    pub shape: NodeShape,
    pub image: Option<NodeImage>,
    pub label: LabelStyle,
}

impl Default for NodeStyle {
    fn default() -> Self {
        Self {
            fill: NodeFill::default(),
            stroke: DEFAULT_NODE_STROKE,
            stroke_width: 1.5,
            opacity: 1.0,
            label_size: 12.0,
            scale: 1.0,
            shape: NodeShape::Square,
            image: None,
            label: LabelStyle::default(),
        }
    }
}

/// Routing of one edge, resolved per edge instead of per canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeCurve {
    /// Historical behavior: lone edges run straight, bundles curve.
    #[default]
    Auto,
    /// Always a straight segment.
    Straight,
    /// Always a curved segment, even when unbundled.
    Bezier,
    /// Single-corner taxi route.
    Taxi,
    /// Orthogonal route with up to two bends.
    Orthogonal,
}

/// Resolved appearance of one edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeStyle {
    pub tint: u32,
    pub width: f32,
    pub opacity: f32,
    pub arrow_scale: f32,
    pub label_size: f32,
    pub arrow: ArrowKind,
    pub curve: EdgeCurve,
    /// Dash pattern in screen pixels; none draws a solid line.
    pub dash: Option<EdgeDash>,
    pub label: LabelStyle,
}

/// Dash pattern of an edge shaft: ink length followed by gap length.
///
/// Both lengths are screen pixels; arrowheads always stay solid so the
/// direction keeps reading at any dash density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeDash {
    pub on: f32,
    pub off: f32,
}

impl EdgeDash {
    /// Dash with `on` ink units and `off` gap units.
    pub fn new(on: f32, off: f32) -> Self {
        Self { on, off }
    }
}

impl Default for EdgeStyle {
    fn default() -> Self {
        Self {
            tint: DEFAULT_EDGE_TINT,
            width: 1.5,
            opacity: 1.0,
            arrow_scale: 1.0,
            label_size: 11.0,
            arrow: ArrowKind::Triangle,
            curve: EdgeCurve::Auto,
            dash: None,
            label: LabelStyle::default(),
        }
    }
}

/// Partial node appearance; set fields override the base on resolution.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeStylePatch {
    pub fill: Option<NodeFill>,
    pub stroke: Option<u32>,
    pub stroke_width: Option<f32>,
    pub opacity: Option<f32>,
    pub label_size: Option<f32>,
    pub scale: Option<f32>,
    pub shape: Option<NodeShape>,
    pub image: Option<Option<NodeImage>>,
    pub label: Option<LabelStyle>,
}

impl NodeStylePatch {
    /// True when the patch carries no override.
    pub fn is_empty(&self) -> bool {
        self.fill.is_none()
            && self.stroke.is_none()
            && self.stroke_width.is_none()
            && self.opacity.is_none()
            && self.label_size.is_none()
            && self.scale.is_none()
            && self.shape.is_none()
            && self.image.is_none()
            && self.label.is_none()
    }

    /// Patch selecting a node through the bypass channel.
    pub fn selected() -> Self {
        Self {
            fill: Some(NodeFill::solid(SELECTED_NODE_FILL)),
            ..Self::default()
        }
    }

    /// Patch marking the hovered node through the bypass channel.
    pub fn hovered() -> Self {
        Self {
            fill: Some(NodeFill::solid(HOVER_NODE_FILL)),
            ..Self::default()
        }
    }

    /// Patch tinting a node, used for result group coloring.
    pub fn tinted(fill: u32) -> Self {
        Self {
            fill: Some(NodeFill::solid(fill)),
            ..Self::default()
        }
    }

    /// Patch filling a node with a linear gradient.
    pub fn gradient_fill(fill: NodeFill) -> Self {
        Self {
            fill: Some(fill),
            ..Self::default()
        }
    }

    /// Patch resizing a node, used for score-driven size mapping.
    pub fn rescaled(scale: f32) -> Self {
        Self {
            scale: Some(scale),
            ..Self::default()
        }
    }

    /// Patch reshaping a node.
    pub fn reshaped(shape: NodeShape) -> Self {
        Self {
            shape: Some(shape),
            ..Self::default()
        }
    }

    /// Patch showing a local background image on a node.
    pub fn with_image(image: NodeImage) -> Self {
        Self {
            image: Some(Some(image)),
            ..Self::default()
        }
    }

    /// Patch clearing any background image from a node.
    pub fn without_image() -> Self {
        Self {
            image: Some(None),
            ..Self::default()
        }
    }

    /// Patch replacing the label appearance.
    pub fn with_label(label: LabelStyle) -> Self {
        Self {
            label: Some(label),
            ..Self::default()
        }
    }

    pub fn apply_to(&self, base: &NodeStyle) -> NodeStyle {
        NodeStyle {
            fill: self.fill.unwrap_or(base.fill),
            stroke: self.stroke.unwrap_or(base.stroke),
            stroke_width: self.stroke_width.unwrap_or(base.stroke_width),
            opacity: self.opacity.unwrap_or(base.opacity),
            label_size: self.label_size.unwrap_or(base.label_size),
            scale: self.scale.unwrap_or(base.scale),
            shape: self.shape.unwrap_or(base.shape),
            image: self.image.clone().unwrap_or_else(|| base.image.clone()),
            label: self.label.unwrap_or(base.label),
        }
    }

    /// Applies the patch, exposed for selector sheets in the same crate family.
    pub fn apply_to_style(&self, base: &NodeStyle) -> NodeStyle {
        self.apply_to(base)
    }
}

/// Partial edge appearance; set fields override the base on resolution.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeStylePatch {
    pub tint: Option<u32>,
    pub width: Option<f32>,
    pub opacity: Option<f32>,
    pub arrow_scale: Option<f32>,
    pub label_size: Option<f32>,
    pub arrow: Option<ArrowKind>,
    pub curve: Option<EdgeCurve>,
    pub dash: Option<Option<EdgeDash>>,
    pub label: Option<LabelStyle>,
}

impl EdgeStylePatch {
    /// True when the patch carries no override.
    pub fn is_empty(&self) -> bool {
        self.tint.is_none()
            && self.width.is_none()
            && self.opacity.is_none()
            && self.arrow_scale.is_none()
            && self.label_size.is_none()
            && self.arrow.is_none()
            && self.curve.is_none()
            && self.dash.is_none()
            && self.label.is_none()
    }

    /// Patch highlighting an edge through the bypass channel.
    pub fn highlighted() -> Self {
        Self {
            tint: Some(HIGHLIGHT_EDGE_TINT),
            width: Some(3.0),
            ..Self::default()
        }
    }

    /// Patch recoloring an edge, e.g. from an execution tone token.
    pub fn tinted(tint: u32) -> Self {
        Self {
            tint: Some(tint),
            ..Self::default()
        }
    }

    /// Patch thickening an edge, used for spanning-tree emphasis.
    pub fn widened() -> Self {
        Self {
            width: Some(3.5),
            ..Self::default()
        }
    }

    /// Patch reheading an edge.
    pub fn reheaded(arrow: ArrowKind) -> Self {
        Self {
            arrow: Some(arrow),
            ..Self::default()
        }
    }

    /// Patch rerouting an edge.
    pub fn recurved(curve: EdgeCurve) -> Self {
        Self {
            curve: Some(curve),
            ..Self::default()
        }
    }

    /// Patch dashing an edge shaft with `on` ink and `off` gap units.
    pub fn dashed(on: f32, off: f32) -> Self {
        Self {
            dash: Some(Some(EdgeDash::new(on, off))),
            ..Self::default()
        }
    }

    /// Patch restoring the solid shaft.
    pub fn solid() -> Self {
        Self {
            dash: Some(None),
            ..Self::default()
        }
    }

    /// Patch replacing the label appearance.
    pub fn with_label(label: LabelStyle) -> Self {
        Self {
            label: Some(label),
            ..Self::default()
        }
    }

    pub fn apply_to(&self, base: &EdgeStyle) -> EdgeStyle {
        EdgeStyle {
            tint: self.tint.unwrap_or(base.tint),
            width: self.width.unwrap_or(base.width),
            opacity: self.opacity.unwrap_or(base.opacity),
            arrow_scale: self.arrow_scale.unwrap_or(base.arrow_scale),
            label_size: self.label_size.unwrap_or(base.label_size),
            arrow: self.arrow.unwrap_or(base.arrow),
            curve: self.curve.unwrap_or(base.curve),
            dash: self.dash.unwrap_or(base.dash),
            label: self.label.unwrap_or(base.label),
        }
    }

    /// Applies the patch, exposed for selector sheets in the same crate family.
    pub fn apply_to_edge(&self, base: &EdgeStyle) -> EdgeStyle {
        self.apply_to(base)
    }
}

/// Framework-agnostic theme tokens mapped onto a stylesheet.
///
/// The render layer owns this value object so it never depends on a widget
/// theme; kit applications translate their semantic colors into tokens once
/// per theme change and build a sheet from them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphTokens {
    pub node_fill: u32,
    pub node_stroke: u32,
    pub edge_tint: u32,
    pub selected_fill: u32,
    pub hover_fill: u32,
    pub highlighted_edge: u32,
    /// Fill of a compound container background.
    pub compound_fill: u32,
    /// Stroke of a compound container border.
    pub compound_border: u32,
    /// Text color of a compound container title.
    pub compound_title: u32,
    /// Fill of the rubber-band box-selection rectangle, always `0xRRGGBB`.
    ///
    /// Translucency travels through the `Quad` command opacity, not the hex.
    pub rubber_band_fill: u32,
    /// Stroke of the rubber-band box-selection rectangle.
    pub rubber_band_stroke: u32,
    pub label_size: f32,
    pub edge_label_size: f32,
    pub stroke_width: f32,
    /// Execution status palette. Execution overlays map node/edge tones onto
    /// these tokens so a host's semantic colors flow into the canvas without
    /// the kernel depending on any widget theme.
    pub status_success: u32,
    pub status_warning: u32,
    pub status_destructive: u32,
    pub status_running: u32,
    pub status_info: u32,
}

impl GraphTokens {
    /// Light-theme palette; identical to the historical hard-coded values.
    pub fn light() -> Self {
        Self::default()
    }

    /// Dark-theme palette. Hosts may override any field per theme.
    pub fn dark() -> Self {
        Self {
            node_fill: 0x3b6ea5,
            node_stroke: 0x9db4cc,
            edge_tint: 0x6f7d8f,
            selected_fill: 0xff9f2e,
            hover_fill: 0x6fa0c8,
            highlighted_edge: 0xc9a23a,
            compound_fill: 0x2a3038,
            compound_border: 0x5a6375,
            compound_title: 0xd8dee9,
            rubber_band_fill: 0x4a9eff,
            rubber_band_stroke: 0x99bbff,
            status_success: 0x4caf78,
            status_warning: 0xe0a53b,
            status_destructive: 0xe05a5a,
            status_running: 0x5aa9e0,
            status_info: 0x7a8fa6,
            ..Self::default()
        }
    }
}

/// Semantic tone of an execution mark, independent of any business workflow.
///
/// Producers project their own run signals (current node, failure, critical
/// path, slow nodes) onto these tones; the kernel only maps a tone onto the
/// host's status color token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionTone {
    Success,
    Warning,
    Destructive,
    Running,
    Info,
}

impl GraphTokens {
    /// Resolves a semantic execution tone onto the matching status color.
    pub fn status_color(&self, tone: ExecutionTone) -> u32 {
        match tone {
            ExecutionTone::Success => self.status_success,
            ExecutionTone::Warning => self.status_warning,
            ExecutionTone::Destructive => self.status_destructive,
            ExecutionTone::Running => self.status_running,
            ExecutionTone::Info => self.status_info,
        }
    }
}

/// Optional rich content drawn inside a node body, on top of its label.
///
/// The kernel only plans text; icon glyph selection, fonts and wrapping stay
/// with the host adapter. A consumer supplies content per node; nodes without
/// content keep the plain shape-and-label rendering.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeContent {
    /// Short glyph or icon string, e.g. a monogram or symbol.
    pub icon: Option<String>,
    /// Secondary line under the node label.
    pub subtitle: Option<String>,
    /// Small status badge string.
    pub badge: Option<String>,
    /// Tone used to color the badge; `None` keeps the label color.
    pub badge_tone: Option<ExecutionTone>,
}

impl NodeContent {
    pub fn is_empty(&self) -> bool {
        self.icon.is_none() && self.subtitle.is_none() && self.badge.is_none()
    }
}

impl Default for GraphTokens {
    fn default() -> Self {
        Self {
            node_fill: crate::fill::DEFAULT_NODE_FILL,
            node_stroke: DEFAULT_NODE_STROKE,
            edge_tint: DEFAULT_EDGE_TINT,
            selected_fill: crate::fill::SELECTED_NODE_FILL,
            hover_fill: crate::fill::HOVER_NODE_FILL,
            highlighted_edge: HIGHLIGHT_EDGE_TINT,
            compound_fill: 0xe8eef7,
            compound_border: 0x8a93a6,
            compound_title: 0x39424e,
            rubber_band_fill: 0x4a9eff,
            rubber_band_stroke: 0x2255aa,
            label_size: crate::text::DEFAULT_LABEL_SIZE,
            edge_label_size: crate::text::DEFAULT_EDGE_LABEL_SIZE,
            stroke_width: 1.5,
            status_success: 0x2e7d4f,
            status_warning: 0xb8860b,
            status_destructive: 0xc62828,
            status_running: 0x1565c0,
            status_info: 0x546e7a,
        }
    }
}

/// Default styles shared by every element.
#[derive(Clone, Debug, Default)]
pub struct StyleSheet {
    pub node: NodeStyle,
    pub edge: EdgeStyle,
}

impl StyleSheet {
    /// Builds default styles from theme tokens without per-field overwrites.
    ///
    /// Selection, hover, and highlight colors stay in the bypass channel; the
    /// sheet only carries the resting appearance derived from the tokens.
    pub fn from_tokens(tokens: &GraphTokens) -> Self {
        let mut sheet = Self::default();
        sheet.node.fill = crate::fill::NodeFill::solid(tokens.node_fill);
        sheet.node.stroke = tokens.node_stroke;
        sheet.node.stroke_width = tokens.stroke_width;
        sheet.node.label_size = tokens.label_size;
        sheet.edge.tint = tokens.edge_tint;
        sheet.edge.label_size = tokens.edge_label_size;
        sheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::NodeFill;

    #[test]
    fn solid_fill_stays_the_default_appearance() {
        assert_eq!(
            NodeStyle::default().fill,
            NodeFill::solid(crate::fill::DEFAULT_NODE_FILL)
        );
        assert!(NodeStyle::default().fill.is_solid());
        assert_eq!(NodeFill::solid(0x112233).solid_fallback(), 0x112233);
    }

    #[test]
    fn shape_and_arrow_defaults_keep_legacy_look() {
        use crate::arrows::ArrowKind;
        use crate::shapes::NodeShape;

        assert_eq!(NodeStyle::default().shape, NodeShape::Square);
        assert_eq!(EdgeStyle::default().arrow, ArrowKind::Triangle);
        let reshaped = NodeStylePatch::reshaped(NodeShape::Circle).apply_to(&NodeStyle::default());
        assert_eq!(reshaped.shape, NodeShape::Circle);
        let reheaded = EdgeStylePatch::reheaded(ArrowKind::Diamond).apply_to(&EdgeStyle::default());
        assert_eq!(reheaded.arrow, ArrowKind::Diamond);
    }

    #[test]
    fn gradient_patch_replaces_the_whole_fill() {
        let base = NodeStyle::default();
        let patch = NodeStylePatch::gradient_fill(NodeFill::gradient(0x111111, 0x222222, 90.0));
        assert!(!patch.is_empty());
        let resolved = patch.apply_to(&base);
        assert_eq!(resolved.fill.start, 0x111111);
        assert_eq!(resolved.fill.end, 0x222222);
    }

    #[test]
    fn status_tokens_resolve_each_execution_tone() {
        let tokens = GraphTokens::default();
        assert_eq!(tokens.status_color(ExecutionTone::Success), tokens.status_success);
        assert_eq!(tokens.status_color(ExecutionTone::Warning), tokens.status_warning);
        assert_eq!(tokens.status_color(ExecutionTone::Destructive), tokens.status_destructive);
        assert_eq!(tokens.status_color(ExecutionTone::Running), tokens.status_running);
        assert_eq!(tokens.status_color(ExecutionTone::Info), tokens.status_info);
        // Light and dark palettes both supply every tone.
        let dark = GraphTokens::dark();
        for tone in [
            ExecutionTone::Success,
            ExecutionTone::Warning,
            ExecutionTone::Destructive,
            ExecutionTone::Running,
            ExecutionTone::Info,
        ] {
            assert_ne!(dark.status_color(tone), 0, "dark tone must be defined");
        }
    }

    #[test]
    fn tokens_build_resting_styles_without_bypass_colors() {
        let tokens = GraphTokens {
            node_fill: 0x112233,
            node_stroke: 0x445566,
            edge_tint: 0x778899,
            label_size: 13.0,
            edge_label_size: 10.0,
            stroke_width: 2.0,
            ..GraphTokens::default()
        };
        let sheet = StyleSheet::from_tokens(&tokens);
        assert_eq!(sheet.node.fill, NodeFill::solid(0x112233));
        assert_eq!(sheet.node.stroke, 0x445566);
        assert_eq!(sheet.edge.tint, 0x778899);
        assert_eq!(sheet.node.label_size, 13.0);
        assert_eq!(sheet.edge.label_size, 10.0);
        assert_eq!(sheet.node.stroke_width, 2.0);
        let defaults = StyleSheet::from_tokens(&GraphTokens::default());
        assert_eq!(defaults.node.fill, NodeStyle::default().fill);
        assert_eq!(defaults.edge.tint, EdgeStyle::default().tint);
    }

    #[test]
    fn image_defaults_to_none_and_patch_sets_and_clears() {
        use crate::image::{ImageFit, NodeImage};

        assert!(NodeStyle::default().image.is_none());
        assert!(NodeStylePatch::default().is_empty());
        let base = NodeStyle::default();
        let spec = NodeImage::new("/tmp/a.png", ImageFit::Cover);
        let set = NodeStylePatch::with_image(spec.clone()).apply_to(&base);
        assert_eq!(set.image, Some(spec));
        assert!(
            !NodeStylePatch::with_image(NodeImage::new("/tmp/a.png", ImageFit::Contain)).is_empty()
        );
        let mut with_image = base.clone();
        with_image.image = set.image;
        let cleared = NodeStylePatch::without_image().apply_to(&with_image);
        assert!(cleared.image.is_none());
        let untouched = NodeStylePatch::default().apply_to(&base);
        assert!(untouched.image.is_none());
    }

    #[test]
    fn label_and_curve_patches_apply_and_clear() {
        use crate::text::{LabelAlign, LabelBackground, LabelStyle};

        let styled = LabelStyle {
            align: LabelAlign::Right,
            background: LabelBackground::RoundRect,
            background_color: 0xABCDEF,
            corner_radius: 6.0,
            padding: 5.0,
        };
        let node_patch = NodeStylePatch::with_label(styled);
        assert!(!node_patch.is_empty());
        let applied = node_patch.apply_to(&NodeStyle::default());
        assert_eq!(applied.label, styled);
        let untouched = NodeStylePatch::default().apply_to(&NodeStyle::default());
        assert_eq!(untouched.label, LabelStyle::default());
        let edge_patch = EdgeStylePatch::recurved(EdgeCurve::Taxi);
        assert!(!edge_patch.is_empty());
        let rerouted = edge_patch.apply_to(&EdgeStyle::default());
        assert_eq!(rerouted.curve, EdgeCurve::Taxi);
        assert_eq!(EdgeStyle::default().curve, EdgeCurve::Auto);
        let labeled = EdgeStylePatch::with_label(styled).apply_to(&EdgeStyle::default());
        assert_eq!(labeled.label.background_color, 0xABCDEF);
    }

    #[test]
    fn dash_patches_apply_and_clear() {
        let dashed = EdgeStylePatch::dashed(6.0, 4.0);
        assert!(!dashed.is_empty());
        let applied = dashed.apply_to(&EdgeStyle::default());
        assert_eq!(applied.dash, Some(EdgeDash::new(6.0, 4.0)));
        let cleared = EdgeStylePatch::solid().apply_to(&applied);
        assert_eq!(cleared.dash, None);
        let untouched = EdgeStylePatch::default().apply_to(&EdgeStyle::default());
        assert_eq!(untouched.dash, None);
    }
}
