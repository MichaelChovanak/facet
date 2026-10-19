//! A scenario: the places, people, groups, starting stock, schedule and the
//! scripted fire with its hidden truth. The demo builds the playable
//! 24-resident instance; tests and benchmarks build their own.
//!
//! Indices refer into the spec's own vectors; `Sim::new` allocates the
//! persistent IDs.

use serde::{Deserialize, Serialize};

use super::economy::Good;
use super::groups::GroupKind;
use super::ids::*;
use super::world::{AgentKind, Disposition, LocationKind, Role};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocationSpec {
    pub name: String,
    pub kind: LocationKind,
    pub pos: [f32; 2],
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupSpec {
    pub name: String,
    pub kind: GroupKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub name: String,
    pub kind: AgentKind,
    pub descriptor: String,
    /// Index into `groups` (a household).
    pub household: Option<usize>,
    /// Indices into `locations`.
    pub home: usize,
    pub work: usize,
    pub roles: Vec<Role>,
    pub disposition: Disposition,
    /// Every group they belong to (household included).
    pub groups: Vec<usize>,
    /// Officials of these groups (the council).
    pub official_of: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RelSpec {
    pub from: usize,
    pub to: usize,
    pub honesty: f32,
    pub competence: f32,
    pub affection: f32,
    pub familiarity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnerSpec {
    Agent(usize),
    Group(usize),
}

/// A scripted stretch of someone's day (a delivery round, a guard post):
/// part of their routine, not of any hidden truth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    pub agent: usize,
    pub place: usize,
    pub from: SimTime,
    pub until: SimTime,
    pub note: String,
}

/// Someone off the map for a while (a resident away visiting).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trip {
    pub agent: usize,
    pub leave: SimTime,
    pub back: SimTime,
}

/// The hidden truth of the fire. Never enters any person's context.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fixture {
    /// A local handling accident by `actor`.
    Accident { actor: usize },
    /// `arsonist` (a visitor) sets it deliberately.
    Arson { arsonist: usize },
    /// An accident by `actor`, then `liar` knowingly accuses `accused`,
    /// `after` minutes later, at `place`.
    FalseAccusation { actor: usize, liar: usize, accused: usize, after: i64, place: usize },
}

impl Fixture {
    pub fn name(&self) -> &'static str {
        match self {
            Fixture::Accident { .. } => "accident",
            Fixture::Arson { .. } => "arson",
            Fixture::FalseAccusation { .. } => "false-accusation",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FireSpec {
    pub place: usize,
    pub at: SimTime,
    pub fixture: Fixture,
    /// Share of the place's stored grain lost (0..1).
    pub loss: f32,
    /// Where the alarm is raised.
    pub alarm_at: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioSpec {
    pub name: String,
    pub seed: u64,
    pub start: SimTime,
    pub locations: Vec<LocationSpec>,
    pub edges: Vec<(usize, usize)>,
    pub groups: Vec<GroupSpec>,
    pub agents: Vec<AgentSpec>,
    pub relationships: Vec<RelSpec>,
    pub stock: Vec<(OwnerSpec, Good, i64)>,
    pub errands: Vec<Errand>,
    pub trips: Vec<Trip>,
    pub fire: Option<FireSpec>,
    /// The council's daily meeting hour.
    pub council_hour: i64,
}
