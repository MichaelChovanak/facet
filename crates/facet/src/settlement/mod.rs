//! The settlement prototype: residents who remember what they saw, hear
//! what others say, disagree about what it means, and act on it.
//!
//! ```text
//!   Facet world + completed actions ─► ordered journal (events, privileged truth)
//!        │                                   │
//!        │                     perception & communication projection
//!        │                                   ▼
//!        │          exposures ─► beliefs (provenance families) ─► relationships
//!        │                                   │            └─► group summaries (read-only)
//!        │              routines & social rules ◄─┤
//!        │                                   └─► reasoning queue ─► provider (mock/replay/live)
//!        │                                                              │
//!        └──────────── action arbitration ◄── validated proposals ◄────┘
//! ```
//!
//! - `ids`           typed persistent IDs, sim time, seeded streams
//! - `clock`         the real-time clock (budgets), injectable for tests
//! - `world`         places, the waypoint graph, people
//! - `knowledge`     propositions, evidence, claims, exposures, episodes
//! - `beliefs`       the deterministic revision rule
//! - `relationships` directed edges and the bounded effect table
//! - `groups`        feeds, policies, ballots, derived summaries
//! - `economy`       the grain / firewood / coins ledger, offers, promises
//! - `events`        journal records, inputs, actions, changes
//! - `scenario`      what a scenario provides (the demo builds the 24-resident one)
//! - `sim`           the reducer
//! - `routine`, `actions`, `social`, `council`, `fire`: the reducer's rules
//! - `context`       the one context builder (mock and live share it)
//! - `reasoning`     jobs, budgets, the scheduler and providers
//! - `persistence`   SQLite journal, saves, recordings, replay
//! - `inspect`       inspector projections (and the separate truth view)
//! - `plugin`        the Bevy binding: bodies, arbitration, capture

pub mod actions;
pub mod beliefs;
pub mod clock;
pub mod context;
pub mod council;
pub mod economy;
pub mod events;
pub mod fire;
pub mod groups;
pub mod inspect;
pub mod ids;
pub mod knowledge;
pub mod persistence;
pub mod plugin;
pub mod proposals;
pub mod reasoning;
pub mod relationships;
pub mod routine;
pub mod scenario;
pub mod sim;
pub mod social;
pub mod world;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod persistence_tests;

pub use sim::{Sim, SimConfig};
