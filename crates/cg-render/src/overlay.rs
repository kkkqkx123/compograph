//! Framework-agnostic execution overlay marks.
//!
//! A producer projects its own run signals — current node, failures, critical
//! path, slow nodes, decisions — onto these marks. The kernel only maps a
//! mark's semantic tone onto a host color token and turns it into a bypass
//! patch; it never interprets business state or drives animation. Hosts that
//! want pulse animation or heat shading read the mark metadata directly and
//! advance frames on their own schedule.

use std::collections::HashMap;

use compograph_graph::NodeIndex;

use crate::appearance::{EdgeStylePatch, ExecutionTone, GraphTokens, NodeStylePatch};
use crate::bypass::BypassStore;

/// Heat bucket for a slow/hot node, from coolest (0) to hottest (3).
pub type HeatTier = u8;

/// One node's execution mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExecutionMark {
    pub tone: ExecutionTone,
    /// Whether the host should animate this node (e.g. a running pulse).
    pub pulse: bool,
    /// Whether the node lies on the critical path.
    pub critical: bool,
    /// Relative heat of a slow node; 0 means not heated.
    pub heat_tier: HeatTier,
    /// Whether the node is a decision point.
    pub decision: bool,
}

impl ExecutionMark {
    pub fn new(tone: ExecutionTone) -> Self {
        Self {
            tone,
            pulse: false,
            critical: false,
            heat_tier: 0,
            decision: false,
        }
    }

    pub fn pulsing(mut self) -> Self {
        self.pulse = true;
        self
    }

    pub fn on_critical_path(mut self) -> Self {
        self.critical = true;
        self
    }

    pub fn with_heat(mut self, tier: HeatTier) -> Self {
        self.heat_tier = tier.min(3);
        self
    }

    pub fn decision(mut self) -> Self {
        self.decision = true;
        self
    }
}

/// A read-only set of execution marks keyed by node id.
///
/// Edges carry only a tone: a consumer derives it from its own status
/// priority (running, pinned, error, success) before inserting it here.
#[derive(Clone, Debug, Default)]
pub struct ExecutionOverlay {
    nodes: HashMap<NodeIndex, ExecutionMark>,
    edges: HashMap<(NodeIndex, NodeIndex), ExecutionTone>,
}

impl ExecutionOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_node(&mut self, node: NodeIndex, mark: ExecutionMark) {
        self.nodes.insert(node, mark);
    }

    pub fn mark_edge(&mut self, source: NodeIndex, target: NodeIndex, tone: ExecutionTone) {
        self.edges.insert((source, target), tone);
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.edges.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }

    pub fn node_mark(&self, node: NodeIndex) -> Option<&ExecutionMark> {
        self.nodes.get(&node)
    }

    pub fn edge_tone(&self, source: NodeIndex, target: NodeIndex) -> Option<ExecutionTone> {
        self.edges.get(&(source, target)).copied()
    }

    /// Node bypass patch for `node`, if a mark exists.
    ///
    /// The mark's tone selects a host status color for the node fill.
    pub fn node_patch(&self, node: NodeIndex, tokens: &GraphTokens) -> Option<NodeStylePatch> {
        self.nodes.get(&node).map(|mark| {
            NodeStylePatch::tinted(tokens.status_color(mark.tone))
        })
    }

    /// Edge bypass patch for a directed pair, if a tone exists.
    pub fn edge_patch(
        &self,
        source: NodeIndex,
        target: NodeIndex,
        tokens: &GraphTokens,
    ) -> Option<EdgeStylePatch> {
        self.edges
            .get(&(source, target))
            .map(|tone| EdgeStylePatch::tinted(tokens.status_color(*tone)))
    }

    /// Applies all marks into a bypass store, replacing prior overlay entries.
    ///
    /// Callers own the bypass store and decide when to clear it between runs;
    /// this method only writes the marks it currently holds.
    pub fn apply_to(&self, bypass: &mut BypassStore, tokens: &GraphTokens) {
        for (&node, mark) in &self.nodes {
            bypass.set_node(node, NodeStylePatch::tinted(tokens.status_color(mark.tone)));
        }
        for (&(source, target), tone) in &self.edges {
            bypass.set_edge(source, target, EdgeStylePatch::tinted(tokens.status_color(*tone)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bypass::BypassStore;
    use crate::fill::NodeFill;
    use crate::style::StyleMapper;

    #[test]
    fn marks_keep_metadata_without_interpreting_it() {
        let mark = ExecutionMark::new(ExecutionTone::Running)
            .pulsing()
            .on_critical_path()
            .with_heat(9)
            .decision();
        assert_eq!(mark.tone, ExecutionTone::Running);
        assert!(mark.pulse);
        assert!(mark.critical);
        assert_eq!(mark.heat_tier, 3, "heat tiers clamp at three");
        assert!(mark.decision);
    }

    #[test]
    fn overlay_maps_tones_to_status_tokens() {
        let tokens = GraphTokens::default();
        let mut overlay = ExecutionOverlay::new();
        let a = NodeIndex::new(0);
        let b = NodeIndex::new(1);
        overlay.mark_node(a, ExecutionMark::new(ExecutionTone::Destructive));
        overlay.mark_edge(a, b, ExecutionTone::Success);

        let node_patch = overlay.node_patch(a, &tokens).expect("node mark");
        let resolved = node_patch.apply_to(&crate::appearance::NodeStyle::default());
        assert_eq!(resolved.fill, NodeFill::solid(tokens.status_destructive));

        let edge_patch = overlay.edge_patch(a, b, &tokens).expect("edge mark");
        assert_eq!(
            edge_patch.apply_to(&crate::appearance::EdgeStyle::default()).tint,
            tokens.status_success
        );
        assert!(overlay.node_patch(b, &tokens).is_none());
    }

    #[test]
    fn apply_to_writes_bypass_entries() {
        let tokens = GraphTokens::default();
        let mut overlay = ExecutionOverlay::new();
        let node = NodeIndex::new(2);
        overlay.mark_node(node, ExecutionMark::new(ExecutionTone::Warning));
        let mut bypass = BypassStore::new();
        overlay.apply_to(&mut bypass, &tokens);
        let resolved = bypass.resolve_node(
            &crate::appearance::StyleSheet::default(),
            &StyleMapper::new(),
            node,
            None,
            0,
        );
        assert_eq!(resolved.fill, NodeFill::solid(tokens.status_warning));
        overlay.clear();
        assert!(overlay.is_empty());
    }
}
