//! Repaint wiring: keeps views in sync with graph mutations.
//!
//! The kernel announces mutations into the store's internal event log; this
//! adapter turns them into gpui repaint requests. Because the set of nodes
//! and edges the canvas iterates over can change without a camera move, each
//! accepted mutation marks the calling view dirty so the next frame re-runs
//! painting against the updated structure.

use compograph_graph::{ChangeFilter, GraphStore};
use gpui::{App, Context, Entity, EntityId, Subscription};

use crate::GraphHub;
use crate::subscribe_graph;

/// Subscribes the calling view to structural changes of `store`.
///
/// The returned handle must be retained by the view: dropping it cancels the
/// repaint hook. Each accepted mutation marks the calling view dirty, so the
/// next frame re-runs painting against the updated structure. Call this from
/// inside the view that paints the graph, so the notification lands on that
/// view rather than on an intermediate entity.
pub fn subscribe_repaint<T>(
    cx: &mut Context<T>,
    hub: &Entity<GraphHub>,
    _store: &Entity<GraphStore>,
) -> Subscription
where
    T: 'static,
{
    let view: EntityId = cx.entity_id();
    subscribe_graph(
        cx,
        hub,
        ChangeFilter::ALL,
        move |_this, _event, cx: &mut App| {
            cx.notify(view);
        },
    )
}
