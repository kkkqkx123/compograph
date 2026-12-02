use std::collections::VecDeque;
use std::time::Instant;

use compograph_graph::{AdjacencySnapshot, FixedNodes, GraphStore, NodeIndex, Positions};
use compograph_layout::engine::{CommonOptions, LayoutEngine};
use compograph_layout::lifecycle::LayoutEvent;

/// Node count below which engines run synchronously in one frame.
pub const SYNC_LAYOUT_NODE_LIMIT: usize = 2_000;

/// Depth of the lifecycle record; older entries fall off the front.
pub const MAX_LIFECYCLE_EVENTS: usize = 64;

/// Progress of the active layout for status display.
#[derive(Clone, Copy, Debug, Default)]
pub struct LayoutProgress {
    /// Completed full runs since creation.
    pub generation: u64,
    /// Milliseconds of the latest run.
    pub last_ms: f64,
    /// Whether the latest run produced new positions.
    pub running: bool,
}

/// Keeps [`Positions`] in step with a live [`GraphStore`] for egui apps.
///
/// The driver holds no subscription and spawns no task: the application calls
/// [`LayoutDriver::run`] after mutating the store (or once per frame while an
/// animation is active) and reads [`LayoutDriver::positions`] when painting.
/// Positions live outside the store because structure and embedding have
/// independent life cycles.
pub struct LayoutDriver {
    engine: Box<dyn LayoutEngine>,
    positions: Positions,
    pinned: FixedNodes,
    /// Counts every committed position write; views rebuild indexes only when
    /// this moves, so viewport-only frames reuse cached cells.
    positions_version: u64,
    /// Completed full runs.
    generation: u64,
    /// Milliseconds of the latest run.
    last_run_ms: f64,
    /// Shared sort, fit and spacing inputs forwarded to engines.
    common: CommonOptions,
    /// Ordered lifecycle record drained by callers.
    events: VecDeque<LayoutEvent>,
}

impl LayoutDriver {
    /// Builds a driver and runs `engine` once over the current graph.
    pub fn new(store: &GraphStore, engine: Box<dyn LayoutEngine>) -> Self {
        let snapshot = AdjacencySnapshot::capture(store.graph());
        let mut this = Self {
            engine,
            positions: Positions::new(),
            pinned: FixedNodes::new(),
            positions_version: 0,
            generation: 0,
            last_run_ms: 0.0,
            common: CommonOptions::default(),
            events: VecDeque::new(),
        };
        this.run_inner(store, &snapshot);
        this
    }

    /// Replaces the pinned set; pinned nodes keep their coordinates while
    /// still attracting their neighbours.
    pub fn set_pinned(&mut self, pinned: FixedNodes) {
        self.pinned = pinned;
    }

    /// The pinned nodes.
    pub fn pinned(&self) -> &FixedNodes {
        &self.pinned
    }

    /// Replaces the shared layout inputs forwarded to the engine.
    pub fn set_common(&mut self, common: CommonOptions) {
        self.common = common;
        self.engine.set_common(common);
    }

    /// Runs the engine once over the current graph and commits the result.
    /// Returns whether positions changed. Callers request a repaint when it
    /// returns true or while a transition is active.
    pub fn run(&mut self, store: &GraphStore) -> bool {
        let snapshot = AdjacencySnapshot::capture(store.graph());
        self.run_inner(store, &snapshot)
    }

    /// Positions for painting. The map is keyed by graph node index.
    pub fn positions(&self) -> &Positions {
        &self.positions
    }

    /// Mutable positions for drag handling and direct manipulation.
    pub fn positions_mut(&mut self) -> &mut Positions {
        &mut self.positions
    }

    /// Counts every committed position write.
    pub fn positions_version(&self) -> u64 {
        self.positions_version
    }

    /// Progress for status display.
    pub fn progress(&self) -> LayoutProgress {
        LayoutProgress {
            generation: self.generation,
            last_ms: self.last_run_ms,
            running: false,
        }
    }

    /// Drains the lifecycle record.
    pub fn drain_events(&mut self) -> Vec<LayoutEvent> {
        self.events.drain(..).collect()
    }

    fn run_inner(&mut self, _store: &GraphStore, snapshot: &AdjacencySnapshot) -> bool {
        let started = Instant::now();
        let next = self.engine.layout(snapshot, &self.positions, &self.pinned);
        let changed = next != self.positions;
        if changed {
            self.positions = next;
            self.positions_version += 1;
        }
        // Prune positions for nodes that no longer exist so the map tracks the
        // live graph instead of accumulating stale entries.
        let live: std::collections::HashSet<NodeIndex> =
            snapshot.nodes().iter().copied().collect();
        self.positions.retain(|node, _| live.contains(node));
        self.generation += 1;
        self.last_run_ms = started.elapsed().as_secs_f64() * 1000.0;
        self.push_event(LayoutEvent::Finished { chunks: 1 });
        changed
    }

    fn push_event(&mut self, event: LayoutEvent) {
        if self.events.len() >= MAX_LIFECYCLE_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }
}
