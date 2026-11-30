//! Table-driven checks over store event sequences, batching and undo.
//!
//! Event delivery is deferred: gpui queues emitted events and dispatches them
//! when the outermost update finishes. Mutations and assertions therefore
//! live in separate updates so the queue drains in between. Mutations run
//! through `update_graph`, which drains the store's internal event log and
//! re-emits it through the hub.

use compograph_graph::{
    ChangeFilter, GraphDocument, GraphStore, GraphView, Positions, sync_document,
};
use compograph_host_gpui::{GraphHub, subscribe_graph, update_graph};
use gpui::{App, AppContext, Context, Entity, Subscription, TestAppContext};

struct SequenceRecorder {
    seen: Vec<String>,
    _subscription: Subscription,
}

fn event_name(event: &compograph_graph::GraphChangeEvent) -> String {
    match event {
        compograph_graph::GraphChangeEvent::NodeAdded(_) => "node-added".to_string(),
        compograph_graph::GraphChangeEvent::NodeRemoved(_) => "node-removed".to_string(),
        compograph_graph::GraphChangeEvent::EdgeAdded(_) => "edge-added".to_string(),
        compograph_graph::GraphChangeEvent::EdgeRemoved(_) => "edge-removed".to_string(),
        compograph_graph::GraphChangeEvent::NodeAttrChanged(_) => "node-attr".to_string(),
        compograph_graph::GraphChangeEvent::EdgeAttrChanged(_) => "edge-attr".to_string(),
        compograph_graph::GraphChangeEvent::NodeClassChanged(_) => "node-class".to_string(),
        compograph_graph::GraphChangeEvent::EdgeClassChanged(_) => "edge-class".to_string(),
        compograph_graph::GraphChangeEvent::NodeDataChanged(_) => "node-data".to_string(),
        compograph_graph::GraphChangeEvent::EdgeDataChanged(_) => "edge-data".to_string(),
        compograph_graph::GraphChangeEvent::EdgeEndpointsChanged(_) => "edge-moved".to_string(),
        compograph_graph::GraphChangeEvent::ParentChanged(_) => "parent".to_string(),
        compograph_graph::GraphChangeEvent::CollapsedChanged(_) => "collapsed".to_string(),
        compograph_graph::GraphChangeEvent::StructureReset => "reset".to_string(),
        compograph_graph::GraphChangeEvent::BatchCommitted => "batch".to_string(),
    }
}

impl SequenceRecorder {
    fn new(cx: &mut Context<Self>, hub: &Entity<GraphHub>) -> Self {
        let subscription = subscribe_graph(cx, hub, ChangeFilter::ALL, |this, event, _cx| {
            this.seen.push(event_name(event));
        });
        Self {
            seen: Vec::new(),
            _subscription: subscription,
        }
    }
}

fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<GraphStore>,
    Entity<GraphHub>,
    Entity<SequenceRecorder>,
) {
    let (store, hub) = cx.update(|cx: &mut App| {
        let store = cx.new(|_| GraphStore::new());
        let hub = cx.new(|_| GraphHub);
        (store, hub)
    });
    let watched = hub.clone();
    let recorder = cx.update(|cx: &mut App| cx.new(|cx| SequenceRecorder::new(cx, &watched)));
    (store, hub, recorder)
}

fn seen(cx: &mut TestAppContext, recorder: &Entity<SequenceRecorder>) -> Vec<String> {
    cx.update(|cx| recorder.read(cx).seen.clone())
}

#[gpui::test]
fn nested_batches_broadcast_once(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            graph.begin_batch();
            graph.add_node("a");
            graph.begin_batch();
            graph.add_node("b");
            graph.end_batch();
            graph.add_node("c");
            assert!(graph.in_batch());
            graph.end_batch();
        });
    });
    assert_eq!(seen(cx, &recorder), vec!["batch".to_string()]);
    assert_eq!(cx.update(|cx| store.read(cx).node_count()), 3);
}

#[gpui::test]
fn empty_batches_stay_silent(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            graph.begin_batch();
            assert!(!graph.end_batch());
        });
    });
    assert!(seen(cx, &recorder).is_empty());
}

#[gpui::test]
fn node_removal_reports_edges_first_and_clears_tables(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            let a = graph.add_node("a");
            let b = graph.add_node("b");
            let edge = graph.add_edge(a, b, 1.0);
            graph.set_edge_attr(edge, "kind", compograph_graph::DataValue::Text("x".into()));
            graph.add_edge_class(edge, "fast");
            graph.add_edge(b, b, 2.0);
            graph.remove_node(a);
        });
    });
    let sequence = seen(cx, &recorder);
    assert_eq!(
        sequence,
        vec![
            "node-added",
            "node-added",
            "edge-added",
            "edge-attr",
            "edge-class",
            "edge-added",
            "edge-removed",
            "node-removed",
        ]
    );
    cx.update(|cx| {
        store.update(cx, |graph, _cx| {
            assert_eq!(graph.node_count(), 1);
            assert_eq!(graph.edge_count(), 1);
            assert!(
                graph
                    .edge_attrs(compograph_graph::EdgeIndex::new(0))
                    .is_empty()
            );
        });
    });
}

#[gpui::test]
fn reconnect_moves_endpoints_without_add_or_remove(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            let a = graph.add_node("a");
            let b = graph.add_node("b");
            let c = graph.add_node("c");
            let edge = graph.add_edge(a, b, 3.0);
            graph.set_edge_attr(edge, "kind", compograph_graph::DataValue::Text("x".into()));
            let moved = graph.reconnect_edge(edge, a, c).expect("reconnect works");
            assert_eq!(graph.edge_endpoints(moved), Some((a, c)));
            assert_eq!(
                graph.edge_attr(moved, "kind"),
                Some(compograph_graph::DataValue::Text("x".into()))
            );
            assert!(graph.reconnect_edge(moved, a, c).is_none());
            assert!(
                graph
                    .reconnect_edge(moved, a, compograph_graph::NodeIndex::new(99))
                    .is_none()
            );
        });
    });
    let sequence = seen(cx, &recorder);
    assert_eq!(
        sequence,
        vec![
            "node-added",
            "node-added",
            "node-added",
            "edge-added",
            "edge-attr",
            "edge-moved",
        ]
    );
}

#[gpui::test]
fn payload_edits_announce_data_events(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            let a = graph.add_node("a");
            let b = graph.add_node("b");
            let edge = graph.add_edge(a, b, 1.0);
            assert!(graph.set_node_label(a, "alpha"));
            assert!(!graph.set_node_label(a, "alpha"));
            assert!(!graph.set_node_label(compograph_graph::NodeIndex::new(99), "x"));
            assert!(graph.set_edge_weight(edge, 2.5));
            assert!(!graph.set_edge_weight(edge, f32::NAN));
            assert!(!graph.set_edge_weight(compograph_graph::EdgeIndex::new(77), 1.0));
        });
    });
    assert_eq!(
        seen(cx, &recorder),
        vec![
            "node-added",
            "node-added",
            "edge-added",
            "node-data",
            "edge-data",
        ]
    );
}

#[gpui::test]
fn undo_groups_batches_and_redo_reapplies(cx: &mut TestAppContext) {
    let (store, hub, recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            assert!(!graph.can_undo());
            assert!(!graph.undo());
            let a = graph.add_node("a");
            graph.batch(|graph| {
                graph.add_node("b");
                graph.add_edge(a, compograph_graph::NodeIndex::new(1), 1.0);
                assert!(!graph.undo());
            });
            assert_eq!(graph.history_len(), 2);
            assert!(graph.undo());
            assert_eq!(graph.node_count(), 1);
            assert!(graph.redo());
            assert_eq!(graph.node_count(), 2);
            assert_eq!(graph.edge_count(), 1);
            assert!(graph.undo());
            assert_eq!(graph.node_count(), 1);
            assert!(graph.undo());
            assert_eq!(graph.node_count(), 0);
            assert!(!graph.can_undo());
            assert!(graph.redo());
            assert_eq!(graph.node_count(), 1);
        });
    });
    assert!(seen(cx, &recorder).contains(&"batch".to_string()));
}

#[gpui::test]
fn sync_updates_in_place_and_replaces_on_reshape(cx: &mut TestAppContext) {
    let (store, hub, _recorder) = setup(cx);
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            let a = graph.add_node("a");
            let b = graph.add_node("b");
            graph.add_edge(a, b, 1.0);
        });
    });
    cx.update(|cx| {
        store.update(cx, |graph, _cx| {
            let mut positions = Positions::new();
            let mut document = GraphDocument::collect_from_store(graph, &Positions::new());
            document.nodes[0].label = "alpha".to_string();
            document.nodes[0].position = Some([7.0, 8.0]);
            let report =
                sync_document(graph, &document, &mut positions).expect("in-place sync works");
            assert!(!report.replaced);
            assert_eq!(report.updated, 2);
            assert_eq!(report.added, 0);
            assert_eq!(
                graph
                    .node_data(compograph_graph::NodeIndex::new(0))
                    .unwrap()
                    .label,
                "alpha"
            );
        });
    });
    cx.update(|cx| {
        store.update(cx, |graph, _cx| {
            let mut positions = Positions::new();
            let document = GraphDocument {
                nodes: vec![
                    compograph_graph::NodeEntry {
                        id: 10,
                        label: "x".to_string(),
                        ..Default::default()
                    },
                    compograph_graph::NodeEntry {
                        id: 11,
                        label: "y".to_string(),
                        position: Some([1.0, 1.0]),
                        ..Default::default()
                    },
                ],
                edges: vec![compograph_graph::EdgeEntry {
                    source: 10,
                    target: 11,
                    weight: 2.0,
                    ..Default::default()
                }],
            };
            let report = sync_document(graph, &document, &mut positions).expect("replace works");
            assert!(report.replaced);
            assert_eq!(report.added, 2);
            assert_eq!(report.removed, 2);
            assert_eq!(graph.node_count(), 2);
            assert_eq!(graph.edge_count(), 1);
        });
    });
    cx.update(|cx| {
        store.update(cx, |graph, _cx| {
            let mut positions = Positions::new();
            let bad = GraphDocument {
                nodes: vec![compograph_graph::NodeEntry {
                    id: 0,
                    label: "a".to_string(),
                    ..Default::default()
                }],
                edges: vec![compograph_graph::EdgeEntry {
                    source: 0,
                    target: 9,
                    weight: 1.0,
                    ..Default::default()
                }],
            };
            assert!(sync_document(graph, &bad, &mut positions).is_err());
            assert_eq!(graph.node_count(), 2);
        });
    });
}

#[gpui::test]
fn compound_adjacency_follows_structure_changes(cx: &mut TestAppContext) {
    let (store, hub, _recorder) = setup(cx);
    let (a, b, c) = cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            let a = graph.add_node("a");
            let b = graph.add_node("b");
            let c = graph.add_node("c");
            graph.add_edge(a, b, 1.0);
            graph.add_edge(b, c, 1.0);
            (a, b, c)
        })
    });
    cx.update(|cx| {
        update_graph(&store, &hub, cx, |graph| {
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, c]);
                assert_eq!(view.degree(b), 2);
            }

            graph.set_parent(c, Some(b)).expect("parent mounts");
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, c]);
            }

            assert!(graph.set_collapsed(b, true));
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, b]);
                assert_eq!(view.successors(b), vec![b]);
                assert_eq!(view.predecessors(b), vec![a, b]);
                assert_eq!(view.degree(b), 2);
                assert_eq!(view.node_ids(), vec![a, b]);
            }

            assert!(graph.undo());
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, c]);
                assert_eq!(view.degree(b), 2);
            }

            let d = graph.add_node("d");
            let edge = graph.add_edge(b, d, 1.0);
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, c, d]);
            }
            assert!(graph.remove_edge(edge).is_some());
            {
                let view: &dyn GraphView = graph;
                assert_eq!(view.neighbors(b), vec![a, c]);
                assert_eq!(view.successors(b), vec![c]);
                assert_eq!(view.predecessors(b), vec![a]);
            }
        });
    });
}
