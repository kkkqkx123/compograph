//! gpui host adapter for the compograph kernel.
//!
//! The kernel crates (`compograph-graph`, `compograph-layout`,
//! `compograph-render`, `compograph-interact`) depend on no UI framework.
//! This crate restores the reactive wiring gpui applications expect:
//!
//! - [`GraphHub`] is the subscription point. Kernel mutations accumulate in
//!   [`GraphStore`]'s internal event log; [`update_graph`] drains that log
//!   after each update and emits the events through the hub.
//! - [`subscribe_graph`] keeps the historical `ChangeFilter`-based
//!   subscription semantics, now backed by the hub.
//!
//! Applications create one hub per store and route every mutation through
//! [`update_graph`].

use gpui::{App, Context, Entity, EventEmitter, Subscription};

use compograph_graph::{ChangeFilter, GraphChangeEvent, GraphStore};

pub mod canvas;
pub mod driver;
pub mod refresh;
pub mod theme;

pub use canvas::graph_view;
pub use driver::{LayoutDriver, LayoutProgress, SYNC_LAYOUT_NODE_LIMIT};
pub use refresh::subscribe_repaint;

/// Subscription point for graph change events.
///
/// The kernel cannot implement `EventEmitter` without depending on gpui, so
/// the adapter owns this thin hub: mutations drained from the store's event
/// log are re-emitted here, and views subscribe to the hub instead of the
/// store.
pub struct GraphHub;

impl EventEmitter<GraphChangeEvent> for GraphHub {}

/// Runs `f` against the store and forwards announced events to `hub`.
///
/// This replaces the historical pattern where store methods emitted through
/// `gpui::Context` themselves. The return value of `f` passes through.
pub fn update_graph<R>(
    store: &Entity<GraphStore>,
    hub: &Entity<GraphHub>,
    cx: &mut App,
    f: impl FnOnce(&mut GraphStore) -> R,
) -> R {
    let (result, events) = store.update(cx, |graph, _| {
        let result = f(graph);
        (result, graph.drain_events().collect::<Vec<_>>())
    });
    if !events.is_empty() {
        hub.update(cx, |_, cx| {
            for event in events {
                cx.emit(event);
            }
        });
    }
    result
}

/// Subscribe `T` to graph mutations accepted by `filter`.
///
/// The callback receives the application handle alongside the event, because
/// reacting usually means reading other entities that the event refers to.
/// The returned handle must be retained by the subscriber; dropping it
/// cancels the subscription. Events rejected by the filter never invoke
/// `on_change`.
pub fn subscribe_graph<T>(
    cx: &mut Context<T>,
    hub: &Entity<GraphHub>,
    filter: ChangeFilter,
    mut on_change: impl FnMut(&mut T, &GraphChangeEvent, &mut App) + 'static,
) -> Subscription
where
    T: 'static,
{
    cx.subscribe(hub, move |this, _hub, event, cx| {
        if filter.accepts(event) {
            on_change(this, event, cx);
        }
    })
}
