use compograph_render::GraphTokens;

/// Builds graph tokens from egui visuals.
///
/// Selection and hyperlink colors carry the accent, widget fills carry the
/// node and hover states, and container chrome follows the panel fills, so the
/// canvas tracks the active egui theme in both light and dark mode. Kernel
/// tokens carry no alpha; translucency travels through the command-level
/// opacity fields instead.
pub fn from_visuals(visuals: &egui::Visuals) -> GraphTokens {
    let base = if visuals.dark_mode {
        GraphTokens::dark()
    } else {
        GraphTokens::light()
    };
    GraphTokens {
        node_fill: color_to_hex(visuals.widgets.inactive.bg_fill),
        node_stroke: color_to_hex(visuals.widgets.inactive.fg_stroke.color),
        edge_tint: color_to_hex(visuals.widgets.noninteractive.fg_stroke.color),
        selected_fill: color_to_hex(visuals.selection.bg_fill),
        hover_fill: color_to_hex(visuals.widgets.hovered.bg_fill),
        highlighted_edge: color_to_hex(visuals.hyperlink_color),
        compound_fill: color_to_hex(visuals.panel_fill),
        compound_border: color_to_hex(visuals.widgets.noninteractive.bg_stroke.color),
        compound_title: color_to_hex(visuals.widgets.noninteractive.fg_stroke.color),
        rubber_band_fill: color_to_hex(visuals.selection.bg_fill),
        rubber_band_stroke: color_to_hex(visuals.selection.stroke.color),
        ..base
    }
}

/// Builds graph tokens from the context's current visuals.
pub fn from_ctx(ctx: &egui::Context) -> GraphTokens {
    let visuals = ctx.global_style().visuals.clone();
    from_visuals(&visuals)
}

/// Converts an egui color into the kernel `0xRRGGBB` hex encoding.
pub fn color_to_hex(color: egui::Color32) -> u32 {
    let [r, g, b, _] = color.to_array();
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}
