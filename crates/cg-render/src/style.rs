//! Layered element styling with per-element bypass overrides.
//!
//! The main styles live in [`StyleSheet`] as plain defaults. [`StyleMapper`]
//! derives patches from typed predicates over labels, degrees, or algorithm
//! result sets; the typed channel owns no string language. The string query
//! subset lives separately in [`SelectorSheet`] for ad-hoc queries and bulk
//! rewrites and stays out of the per-frame paint path. [`BypassStore`] holds
//! transient per-element overrides for selection, hover, and algorithm
//! highlights, so highlights never mutate the main styles.
//!
//! The production frame path resolves defaults through the typed mappers and
//! then applies the bypass. The selector sheet never participates in that
//! path; its typed rules run before its parsed-query rules within its own
//! channel.
//!
//! Concrete vocabularies live in flat sibling modules; this module only
//! re-exports them so existing `style::` paths keep working.

pub use crate::appearance::{
    DEFAULT_EDGE_TINT, DEFAULT_NODE_STROKE, EdgeCurve, EdgeDash, EdgeStyle, EdgeStylePatch,
    ExecutionTone, GraphTokens, HIGHLIGHT_EDGE_TINT, NodeContent, NodeStyle, NodeStylePatch,
    StyleSheet,
};
pub use crate::bypass::BypassStore;
pub use crate::edge_rules::{EdgeMapper, EdgeNumberMap, EdgePredicate, EdgeRule};
pub use crate::fill::{DEFAULT_NODE_FILL, HOVER_NODE_FILL, NodeFill, SELECTED_NODE_FILL};
pub use crate::mapping::{EdgeColorMap, NodeColorMap, color_map, linear_map};
pub use crate::node_rules::{NodeDataTables, NodeNumberMap, NodePredicate, NodeRule, StyleMapper};
pub use crate::palette::{
    MAX_RANK_SCALE, MIN_RANK_SCALE, SCC_GROUP_FILLS, SCC_OVERFLOW_FILL, scale_for_rank, scc_fill,
};
pub use crate::text::{LabelAlign, LabelStyle};

pub(crate) use crate::fill::lerp_rgb;
