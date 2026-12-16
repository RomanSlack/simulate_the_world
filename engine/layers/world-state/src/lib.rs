//! `stw-world-state`: the world's memory (ADR 0007, spec `layers/world-state/README.md`).
//!
//! The base world stays a pure function of (key, seed, data). Every change
//! is an event (`stw.event/1`, [`Event`]) in an append-only log keyed by
//! address; the state at an address is rebuilt by replaying its events
//! through versioned deterministic simulations ([`Sim`]) and cached by
//! `state_id` ([`cache`]). Generators see changes through an [`EventView`]
//! and streaming asks [`World::subtree_has_events`] once per new node.
//!
//! CPU only. Replayable state follows ADR 0008: integers, or CPU f64 with
//! only + - * / sqrt in a fixed order.

pub mod bookmark;
pub mod cache;
pub mod check;
pub mod event;
pub mod index;
pub mod json;
pub mod log;
pub mod merge;
pub mod pool;
pub mod replay;
pub mod toy;
pub mod world;

/// The layer id table moved to `procgen-core` (ADR 0015); re-exported here for compatibility.
pub use stw_procgen_core::layers;

pub use cache::Cache;
pub use event::{Anchor, B3, Event, EventId, InputMode, Inputs, Kind, SimId, SimTime, StateHash, StateId, TICKS_PER_YEAR, Target};
pub use index::{AddressIndex, AnyKey, NodeFlags};
pub use log::{Log, LogHeader};
pub use pool::{ReplayPool, Tier};
pub use replay::{Orphan, ReplayError, ReplayResult, Replayer, Sim, SimRegistry, State, Summary};
pub use merge::{Conflict, Exclusion, Merged, Rule};
pub use world::{EventView, Manifest, ManifestLog, World};
