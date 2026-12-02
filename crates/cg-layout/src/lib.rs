//! Graph layout engines.
//!
//! This crate is part of the framework-agnostic kernel: it holds no UI
//! framework dependency. The host-side reactive executor (`LayoutDriver`)
//! lives in `compograph-host-gpui`.

pub mod anim;
pub mod breadthfirst;
pub mod circle;
pub mod compound;
pub mod concentric;
pub mod engine;
pub mod force;
pub mod grid;
pub mod hierarchical;
pub mod lifecycle;
pub mod preset;
pub mod radial;
pub mod random;
pub mod reaction;
pub mod registry;
pub mod ring;

pub use anim::{
    Easing, PositionTransition, apply_easing, blend_positions, lerp_point, tween_scalar,
};
pub use breadthfirst::{BfsDirection, BreadthFirstLayout, BreadthFirstOptions};
pub use circle::{CircleLayout, CircleOptions};
pub use compound::{
    CompoundSnapshot, GROUP_GAP, apply_compound_postprocess, group_centers, separate_groups,
    separate_groups_with, snap_containers, snap_containers_with,
};
pub use concentric::{ConcentricLayout, ConcentricOptions, ConcentricScoring};
pub use engine::{CommonOptions, LayoutEngine, SortKey};
pub use force::{ForceLayout, ForceOptions, ForceSimulation, boxes_overlap, has_overlaps};
pub use grid::{GridLayout, GridOptions};
pub use hierarchical::{HierarchicalLayout, HierarchicalOptions};
pub use lifecycle::LayoutEvent;
pub use preset::PresetLayout;
pub use radial::{RadialLayout, RadialOptions, RadialScoring};
pub use random::RandomLayout;
pub use reaction::{LAYOUT_FILTER, LayoutWork, work_for};
pub use registry::{DEFAULT_DEMO_RADIUS, LayoutRegistry};
