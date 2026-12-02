use compograph_render::GraphTokens;
use cpui::{Color, Theme};

/// Builds graph tokens from a CPUI theme.
///
/// Selection and the accent carry the accent color, node fills follow the
/// muted surface and hover states, and container chrome follows the panel
/// background, so the canvas tracks the active theme in both light and dark
/// mode. Kernel tokens carry no alpha; translucency travels through the
/// command-level opacity fields instead.
pub fn from_theme(theme: &Theme) -> GraphTokens {
    let base = if theme.is_dark() {
        GraphTokens::dark()
    } else {
        GraphTokens::light()
    };
    GraphTokens {
        node_fill: color_to_hex(theme.muted),
        node_stroke: color_to_hex(theme.foreground),
        edge_tint: color_to_hex(theme.muted_foreground),
        selected_fill: color_to_hex(theme.accent),
        hover_fill: color_to_hex(theme.accent_hover),
        highlighted_edge: color_to_hex(theme.accent),
        compound_fill: color_to_hex(theme.background),
        compound_border: color_to_hex(theme.border),
        compound_title: color_to_hex(theme.muted_foreground),
        rubber_band_fill: color_to_hex(theme.accent),
        rubber_band_stroke: color_to_hex(theme.accent_foreground),
        ..base
    }
}

/// Converts a CPUI color into the kernel `0xRRGGBB` hex encoding.
pub fn color_to_hex(color: Color) -> u32 {
    let r = (color.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (color.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (color.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}
