//! Mapping between gpui-kit semantic theme tokens and the kernel's
//! [`GraphTokens`].
//!
//! The kernel carries plain `0xRRGGBB` hex tints; this adapter translates
//! gpui-kit's `Hsla` semantic colors once per theme change so the graph canvas
//! follows the application's light/dark theme. (Orphan rules keep an inherent
//! `GraphTokens::from_kit` off the table, so the mapping is a free function.)

use compograph_render::GraphTokens;
use gpui::{Hsla, Rgba};
use gpui_component::theme::Theme;

/// Converts an `Hsla` into the kernel's `0xRRGGBB` tint encoding.
///
/// Kernel tokens carry no alpha; translucent drawing goes through the
/// command-level `opacity` fields instead.
fn tint(color: Hsla) -> u32 {
    let rgba = Rgba::from(color);
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    (channel(rgba.r) << 16) | (channel(rgba.g) << 8) | channel(rgba.b)
}

/// Builds graph tokens from a gpui-kit theme.
///
/// Node and selection colors come from the primary/accent pair, chrome
/// (compound containers, edges) from the muted/border pair, so the canvas
/// follows the active kit theme in both light and dark mode.
pub fn from_kit(theme: &Theme) -> GraphTokens {
    let colors = &theme.colors;
    GraphTokens {
        node_fill: tint(colors.primary),
        node_stroke: tint(colors.border),
        edge_tint: tint(colors.border),
        selected_fill: tint(colors.accent),
        hover_fill: tint(colors.muted),
        highlighted_edge: tint(colors.primary),
        compound_fill: tint(colors.group_box),
        compound_border: tint(colors.border),
        compound_title: tint(colors.group_box_foreground),
        rubber_band_fill: tint(colors.accent),
        rubber_band_stroke: tint(colors.primary),
        ..GraphTokens::light()
    }
}
