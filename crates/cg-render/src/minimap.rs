//! Framework-agnostic minimap planning.
//!
//! A minimap is a small overview of the whole graph plus a rectangle showing
//! the current camera viewport. The kernel computes the mapping from model
//! space into the minimap rectangle and emits plain paint commands; hosts and
//! their panels decide where to place the minimap and whether to show it.

use compograph_graph::{NodeIndex, Positions};
use compograph_types::{Point2, Rect, Vec2};

use crate::appearance::GraphTokens;
use crate::camera::Camera;
use crate::commands::{PaintCommand, PaintFill};

/// One node drawn in the minimap: a small rectangle at `origin` with `size`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapNode {
    pub id: NodeIndex,
    pub origin: Point2,
    pub size: Vec2,
}

/// Resolved minimap content in screen pixels, ready to emit as paint commands.
#[derive(Clone, Debug, Default)]
pub struct MinimapView {
    /// Bounds of the minimap panel in screen pixels.
    pub rect: Rect,
    /// Thumbnail rectangles for each node, in screen pixels.
    pub nodes: Vec<MinimapNode>,
    /// Viewport rectangle projected into minimap space, in screen pixels.
    pub viewport: Rect,
}

/// Builds a minimap view from node positions and the current camera.
///
/// `minimap_rect` is where the overview sits on screen. `node_side` is the
/// model-space extent of a node body; node thumbnails scale with the mapping.
/// An empty position set yields a view with no nodes and a centered viewport.
pub fn build_minimap(
    positions: &Positions,
    camera: &Camera,
    viewport_size: Vec2,
    minimap_rect: Rect,
    node_side: f32,
    pad: f32,
) -> MinimapView {
    let graph = crate::export::graph_bounds(positions, pad).unwrap_or(Rect::new(
        Point2::ZERO,
        Vec2::new(1.0, 1.0),
    ));
    let panel = minimap_rect.size;
    // Reserve half a thumbnail on every edge so node thumbnails stay inside
    // the panel even when a node sits on the graph bounding box. One
    // refinement pass is enough: thumb scales linearly with the mapping.
    let mut scale = if graph.size.x > 0.0 && graph.size.y > 0.0 {
        (panel.x / graph.size.x).min(panel.y / graph.size.y)
    } else {
        1.0
    };
    let mut thumb = (node_side * scale).max(1.0);
    let usable = Vec2::new((panel.x - thumb).max(1.0), (panel.y - thumb).max(1.0));
    if graph.size.x > 0.0 && graph.size.y > 0.0 {
        scale = (usable.x / graph.size.x).min(usable.y / graph.size.y);
    }
    thumb = (node_side * scale).max(1.0);
    let used = Vec2::new(graph.size.x * scale, graph.size.y * scale);
    let base = Point2::new(
        minimap_rect.origin.x + (panel.x - used.x) * 0.5,
        minimap_rect.origin.y + (panel.y - used.y) * 0.5,
    );
    let map = |p: Point2| {
        Point2::new(
            base.x + (p.x - graph.origin.x) * scale,
            base.y + (p.y - graph.origin.y) * scale,
        )
    };

    let mut nodes = Vec::with_capacity(positions.len());
    for (&id, &point) in positions {
        let at = map(point);
        nodes.push(MinimapNode {
            id,
            origin: Point2::new(at.x - thumb / 2.0, at.y - thumb / 2.0),
            size: Vec2::new(thumb, thumb),
        });
    }

    // Viewport in model space: camera center ± half the visible model extent.
    let half_w = viewport_size.x / (2.0 * camera.zoom.max(f32::EPSILON));
    let half_h = viewport_size.y / (2.0 * camera.zoom.max(f32::EPSILON));
    let v0 = map(Point2::new(camera.center.x - half_w, camera.center.y - half_h));
    let v1 = map(Point2::new(camera.center.x + half_w, camera.center.y + half_h));

    MinimapView {
        rect: minimap_rect,
        nodes,
        viewport: Rect::from_corners(v0, v1),
    }
}

/// Emits paint commands for a minimap view: panel background, node thumbnails,
/// then the viewport frame on top.
pub fn emit_minimap(view: &MinimapView, tokens: &GraphTokens, out: &mut Vec<PaintCommand>) {
    out.push(PaintCommand::Quad {
        rect_origin: view.rect.origin,
        rect_size: Point2::new(view.rect.size.x, view.rect.size.y),
        fill: PaintFill::Solid(tokens.compound_fill),
        radius: 0.0,
        opacity: 1.0,
    });
    for node in &view.nodes {
        out.push(PaintCommand::Quad {
            rect_origin: node.origin,
            rect_size: Point2::new(node.size.x, node.size.y),
            fill: PaintFill::Solid(tokens.node_fill),
            radius: 0.0,
            opacity: 1.0,
        });
    }
    let far_x = view.viewport.origin.x + view.viewport.size.x;
    let far_y = view.viewport.origin.y + view.viewport.size.y;
    out.push(PaintCommand::Outline {
        points: vec![
            view.viewport.origin,
            Point2::new(far_x, view.viewport.origin.y),
            Point2::new(far_x, far_y),
            Point2::new(view.viewport.origin.x, far_y),
        ],
        width: 1.5,
        color: tokens.rubber_band_stroke,
        opacity: 1.0,
        closed: true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions() -> Positions {
        let mut p = Positions::new();
        p.insert(NodeIndex::new(0), Point2::new(0.0, 0.0));
        p.insert(NodeIndex::new(1), Point2::new(100.0, 50.0));
        p
    }

    #[test]
    fn minimap_maps_all_nodes_inside_the_panel() {
        let panel = Rect::new(Point2::new(600.0, 10.0), Vec2::new(120.0, 90.0));
        let camera = Camera::new(Point2::new(50.0, 25.0), 1.0);
        let view = build_minimap(&positions(), &camera, Vec2::new(800.0, 600.0), panel, 24.0, 4.0);
        assert_eq!(view.nodes.len(), 2);
        for node in &view.nodes {
            assert!(node.origin.x >= panel.origin.x);
            assert!(node.origin.y >= panel.origin.y);
            assert!(node.origin.x + node.size.x <= panel.origin.x + panel.size.x + 1e-3);
            assert!(node.origin.y + node.size.y <= panel.origin.y + panel.size.y + 1e-3);
        }
    }

    #[test]
    fn viewport_shrinks_when_zooming_in() {
        let panel = Rect::new(Point2::new(600.0, 10.0), Vec2::new(120.0, 90.0));
        let wide = build_minimap(
            &positions(),
            &Camera::new(Point2::new(50.0, 25.0), 0.5),
            Vec2::new(800.0, 600.0),
            panel,
            24.0,
            4.0,
        );
        let tight = build_minimap(
            &positions(),
            &Camera::new(Point2::new(50.0, 25.0), 4.0),
            Vec2::new(800.0, 600.0),
            panel,
            24.0,
            4.0,
        );
        assert!(tight.viewport.size.x < wide.viewport.size.x);
        assert!(tight.viewport.size.y < wide.viewport.size.y);
    }

    #[test]
    fn emit_minimap_produces_background_thumbnails_and_frame() {
        let panel = Rect::new(Point2::new(600.0, 10.0), Vec2::new(120.0, 90.0));
        let view = build_minimap(
            &positions(),
            &Camera::new(Point2::new(50.0, 25.0), 1.0),
            Vec2::new(800.0, 600.0),
            panel,
            24.0,
            4.0,
        );
        let mut out = Vec::new();
        emit_minimap(&view, &GraphTokens::light(), &mut out);
        assert_eq!(out.len(), 1 + view.nodes.len() + 1);
        assert!(matches!(out.last(), Some(PaintCommand::Outline { .. })));
    }

    #[test]
    fn empty_graph_yields_a_centered_viewport() {
        let panel = Rect::new(Point2::new(600.0, 10.0), Vec2::new(120.0, 90.0));
        let view = build_minimap(
            &Positions::new(),
            &Camera::new(Point2::ZERO, 1.0),
            Vec2::new(800.0, 600.0),
            panel,
            24.0,
            4.0,
        );
        assert!(view.nodes.is_empty());
        assert!(view.viewport.size.x > 0.0 && view.viewport.size.y > 0.0);
    }
}
