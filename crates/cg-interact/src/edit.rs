//! Edit tools and actions for graph authoring gestures.
//!
//! Gestures only produce [`EditAction`] values; the graph store is never
//! touched here. Consumers validate each action against their own rules and
//! apply it to the store, which keeps undo and business checks on their side.

use compograph_graph::NodeIndex;
use compograph_types::Point2;

/// Active authoring tool of the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditTool {
    /// Pointer selects, drags and box-selects existing content.
    #[default]
    Select,
    /// Pointer pans the viewport.
    Pan,
    /// Tapping blank canvas requests a node at the tap point.
    AddNode,
    /// Dragging from one node to another requests an edge between them.
    Connect,
}

/// Which side of a node an edge port sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortDirection {
    Input,
    Output,
}

/// Identifier of a node port involved in a connect gesture.
///
/// The kernel treats ports as opaque names plus a direction; port typing and
/// compatibility checks stay with the consumer, which owns the domain rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortRef {
    pub name: String,
    pub direction: PortDirection,
}

impl PortRef {
    pub fn input(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            direction: PortDirection::Input,
        }
    }

    pub fn output(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            direction: PortDirection::Output,
        }
    }
}

/// Structural change requested by a gesture.
///
/// Values carry everything the store needs to apply them; existence checks
/// stay with the caller because only it knows the current store contents.
#[derive(Clone, Debug, PartialEq)]
pub enum EditAction {
    /// Add a node at a model-space point.
    AddNode { at: Point2 },
    /// Add an edge from `source` to `target`.
    ///
    /// Ports are optional: a plain node-to-node connect carries `None` on
    /// both sides, while a typed editor fills them from the pressed and
    /// released hotspots.
    Connect {
        source: NodeIndex,
        target: NodeIndex,
        source_port: Option<PortRef>,
        target_port: Option<PortRef>,
    },
    /// Remove nodes in index order; incident edges go with them.
    RemoveNodes(Vec<NodeIndex>),
}

impl EditAction {
    /// Portless connect, preserving the historical node-to-node behavior.
    pub fn connect(source: NodeIndex, target: NodeIndex) -> Self {
        EditAction::Connect {
            source,
            target,
            source_port: None,
            target_port: None,
        }
    }
}

/// In-progress edge request from a press on a source node.
///
/// The draft completes when the pointer releases over a target node, which
/// keeps half-finished gestures representable without touching the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectDraft {
    /// Node where the gesture started.
    pub source: NodeIndex,
    /// Output port the gesture started from, when the press hit a hotspot.
    pub source_port: Option<PortRef>,
}

impl ConnectDraft {
    /// Portless draft; a press that misses all hotspots starts here.
    pub fn new(source: NodeIndex) -> Self {
        Self {
            source,
            source_port: None,
        }
    }

    /// Draft that starts from a specific output port.
    pub fn from_port(source: NodeIndex, source_port: PortRef) -> Self {
        Self {
            source,
            source_port: Some(source_port),
        }
    }

    /// Completes the request with the release target and no target port.
    pub fn finish(self, target: NodeIndex) -> EditAction {
        self.finish_at(target, None)
    }

    /// Completes the request with the release target and its input port.
    pub fn finish_at(self, target: NodeIndex, target_port: Option<PortRef>) -> EditAction {
        EditAction::Connect {
            source: self.source,
            target,
            source_port: self.source_port,
            target_port,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_defaults_to_select() {
        assert_eq!(EditTool::default(), EditTool::Select);
    }

    #[test]
    fn portless_draft_finishes_into_a_portless_connect() {
        let draft = ConnectDraft::new(NodeIndex::new(2));
        assert_eq!(
            draft.finish(NodeIndex::new(5)),
            EditAction::connect(NodeIndex::new(2), NodeIndex::new(5))
        );
    }

    #[test]
    fn typed_draft_carries_both_ports_into_the_action() {
        let draft = ConnectDraft::from_port(NodeIndex::new(2), PortRef::output("out_1"));
        let action = draft.finish_at(NodeIndex::new(5), Some(PortRef::input("in_0")));
        assert_eq!(
            action,
            EditAction::Connect {
                source: NodeIndex::new(2),
                target: NodeIndex::new(5),
                source_port: Some(PortRef::output("out_1")),
                target_port: Some(PortRef::input("in_0")),
            }
        );
    }

    #[test]
    fn port_direction_distinguishes_input_and_output() {
        assert_eq!(PortRef::input("x").direction, PortDirection::Input);
        assert_eq!(PortRef::output("x").direction, PortDirection::Output);
        assert_ne!(PortRef::input("x"), PortRef::output("x"));
    }

    #[test]
    fn actions_carry_their_store_payload() {
        let point = Point2::new(3.0, 4.0);
        let add = EditAction::AddNode { at: point };
        assert_eq!(add, EditAction::AddNode { at: point });
        let remove = EditAction::RemoveNodes(vec![NodeIndex::new(1), NodeIndex::new(7)]);
        let EditAction::RemoveNodes(members) = remove else {
            unreachable!("constructed a node removal");
        };
        assert_eq!(members, vec![NodeIndex::new(1), NodeIndex::new(7)]);
    }
}
