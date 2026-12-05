//! Pointer interaction state for the graph canvas.

pub mod compound_hit;
pub mod edge_select;
pub mod edit;
pub mod handlers;
pub mod hits;
pub mod input;
pub mod input_machine;
pub mod neighborhood;
pub mod node_select;
pub mod policy;

pub use edit::{ConnectDraft, EditAction, EditTool, PortDirection, PortRef};

pub use handlers::{
    NODE_GRAB_TOLERANCE, NODE_HALF_EXTENT, apply_point_select, can_begin_drag, can_grab_node,
    compound_toggle_target, drag_position, drag_position_snapped, edge_hits_rect, edges_in_rect,
    edges_in_rect_for_styles, edges_in_rect_with_options, expand_neighborhood, hover_node_shaped,
    loop_hits_rect, neighborhood_edges, nodes_in_rect, nodes_in_rect_with_labels, normalize_drag,
    press_hit_compound, press_hit_shaped, should_clear_on_blank, snap_point, wheel_zoom_factor,
};
pub use input::{
    BoxSelectState, DragGesture, DragState, InteractLocks, PanState, SelectMode, SelectionState,
};
pub use input_machine::{
    GraphInput, InteractPolicy, InteractState, InteractionOutcome, apply_input,
};
