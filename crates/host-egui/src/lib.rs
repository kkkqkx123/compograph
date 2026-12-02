//! egui host adapter for the compograph kernel.
//!
//! The kernel crates (`compograph-graph`, `compograph-layout`,
//! `compograph-render`, `compograph-interact`) depend on no UI framework.
//! This crate restores the wiring egui applications expect, without retained
//! entities or subscriptions:
//!
//! - [`update_graph`] runs a mutation against the store and returns the
//!   drained kernel events, so the caller decides whether to repaint.
//! - [`LayoutDriver`] keeps model-space [`Positions`] in step with the store
//!   through synchronous engine runs sized for the egui frame budget.
//! - [`canvas`] translates the framework-agnostic paint buffer onto an egui
//!   painter.
//! - [`theme`] maps egui visuals onto the kernel [`GraphTokens`].
//!
//! Applications own their store, driver, and positions as plain values and
//! call [`LayoutDriver::run`] after mutations, then paint the resolved plans
//! each frame.

pub mod canvas;
pub mod driver;
pub mod input;
pub mod theme;

pub use compograph_graph::{ChangeFilter, GraphChangeEvent, GraphStore};
pub use driver::{LayoutDriver, LayoutProgress, SYNC_LAYOUT_NODE_LIMIT};

/// Runs `f` against the store and returns the announced kernel events.
///
/// The caller decides what the events mean for the frame, typically by
/// requesting a repaint when the returned list is non-empty. The return value
/// of `f` passes through alongside the events.
pub fn update_graph<R>(
    store: &mut GraphStore,
    f: impl FnOnce(&mut GraphStore) -> R,
) -> (R, Vec<GraphChangeEvent>) {
    let result = f(store);
    let events: Vec<GraphChangeEvent> = store.drain_events().collect();
    (result, events)
}

/// Keeps the historical filter-based subscription shape for callers that only
/// care about accepted events: runs `on_change` for each drained event the
/// filter accepts.
pub fn for_each_accepted(
    events: &[GraphChangeEvent],
    filter: &ChangeFilter,
    mut on_change: impl FnMut(&GraphChangeEvent),
) {
    for event in events {
        if filter.accepts(event) {
            on_change(event);
        }
    }
}
