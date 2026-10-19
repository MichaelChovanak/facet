//! Households, the council, the town and the neighbouring town.
//!
//! Each group keeps three distinct surfaces:
//!
//! - an **information feed** (announcements and records with their issuers);
//! - **official positions and policies** from authorized actors, with the
//!   ballots that made them;
//! - **derived belief summaries** ([`Summaries`]): distributions of
//!   members' private confidence, public assent and dissent, and who is
//!   unaware. Read-only analytics: never evidence, never delivered.
//!
//! Membership makes communication possible; it confers no knowledge.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ids::*;
use super::knowledge::{Item, Prop};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GroupKind {
    Household,
    Council,
    Town,
    NeighbourTown,
    Watch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Membership {
    pub agent: AgentId,
    pub from: SimTime,
    pub until: Option<SimTime>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeedItem {
    pub at: SimTime,
    pub item: Item,
    pub issuer: AgentId,
    pub event: EventId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    pub kind: GroupKind,
    pub members: Vec<Membership>,
    pub officials: Vec<AgentId>,
    pub feed: Vec<FeedItem>,
}

impl Group {
    pub fn member_at(&self, a: AgentId, t: SimTime) -> bool {
        self.members.iter().any(|m| m.agent == a && m.from <= t && m.until.is_none_or(|u| t < u))
    }
    pub fn current(&self, t: SimTime) -> impl Iterator<Item = AgentId> + '_ {
        self.members.iter().filter(move |m| m.from <= t && m.until.is_none_or(|u| t < u)).map(|m| m.agent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PolicyKind {
    /// Visiting traders need a guard escort near the granary and market.
    EscortTraders,
}

impl PolicyKind {
    pub fn name(self) -> &'static str {
        match self {
            PolicyKind::EscortTraders => "visiting traders must be escorted near the granary",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Proposal {
    Enact(PolicyKind),
    /// Back to normal visitor access.
    Repeal(PolicyId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BallotStatus {
    Open,
    Passed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ballot {
    pub id: BallotId,
    pub group: GroupId,
    pub proposal: Proposal,
    pub proposer: AgentId,
    pub opened: SimTime,
    pub closes: SimTime,
    pub votes: BTreeMap<AgentId, bool>,
    pub status: BallotStatus,
    pub event: EventId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    pub id: PolicyId,
    pub group: GroupId,
    pub kind: PolicyKind,
    pub ballot: BallotId,
    pub enacted: SimTime,
    pub enact_event: EventId,
    pub effective: SimTime,
    pub repealed: Option<(SimTime, BallotId, EventId)>,
    pub enforcement: String,
}

impl Policy {
    pub fn in_force(&self, t: SimTime) -> bool {
        self.effective <= t && self.repealed.is_none_or(|(at, _, _)| t < at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Audience {
    Person(AgentId),
    Gathering(LocationId),
    Council(GroupId),
}

/// What someone said they hold, to whom. Need not match private confidence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublicPosition {
    pub speaker: AgentId,
    pub prop: Prop,
    /// +1 support, -1 opposition.
    pub support: i8,
    pub audience: Audience,
    /// Who heard it.
    pub heard_by: Vec<AgentId>,
    pub at: SimTime,
    pub event: EventId,
}

/// Bucket index for a private confidence (0..5).
pub fn bucket(conf: f32) -> u8 {
    ((conf * 5.0).floor() as i32).clamp(0, 4) as u8
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Aware members by confidence bucket: [0-.2, .2-.4, .4-.6, .6-.8, .8-1].
    pub buckets: [u32; 5],
    pub public_support: u32,
    pub public_oppose: u32,
}

impl Summary {
    pub fn aware(&self) -> u32 {
        self.buckets.iter().sum()
    }
}

/// Incrementally maintained distributions. Each person is counted once per
/// group they belong to (a group's population is its own members).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summaries {
    #[serde(with = "crate::settlement::ids::pairs")]
    pub by: BTreeMap<(GroupId, Prop), Summary>,
    /// Current bucket per person and proposition (absent: unaware).
    #[serde(with = "crate::settlement::ids::pairs")]
    pub held: BTreeMap<(AgentId, Prop), u8>,
    /// Latest public stance per person and proposition.
    #[serde(with = "crate::settlement::ids::pairs")]
    pub public: BTreeMap<(AgentId, Prop), i8>,
}

impl Summaries {
    pub fn on_belief(&mut self, agent: AgentId, groups: &[GroupId], prop: Prop, conf: f32) {
        let b = bucket(conf);
        let old = self.held.insert((agent, prop), b);
        if old == Some(b) {
            return;
        }
        for g in groups {
            let s = self.by.entry((*g, prop)).or_default();
            if let Some(o) = old {
                s.buckets[o as usize] -= 1;
            }
            s.buckets[b as usize] += 1;
        }
    }

    pub fn on_public(&mut self, agent: AgentId, groups: &[GroupId], prop: Prop, support: i8) {
        let old = self.public.insert((agent, prop), support);
        if old == Some(support) {
            return;
        }
        for g in groups {
            let s = self.by.entry((*g, prop)).or_default();
            match old {
                Some(1) => s.public_support -= 1,
                Some(-1) => s.public_oppose -= 1,
                _ => {}
            }
            match support {
                1 => s.public_support += 1,
                -1 => s.public_oppose += 1,
                _ => {}
            }
        }
    }

    /// Someone left a group: take them out of its counts.
    pub fn on_leave(&mut self, agent: AgentId, group: GroupId) {
        let held: Vec<(Prop, u8)> = self.held.range((agent, Prop::FireOccurred { event: EventId(0) })..).take_while(|((a, _), _)| *a == agent).map(|((_, p), b)| (*p, *b)).collect();
        for (p, b) in held {
            if let Some(s) = self.by.get_mut(&(group, p)) {
                s.buckets[b as usize] -= 1;
            }
        }
        let public: Vec<(Prop, i8)> = self.public.range((agent, Prop::FireOccurred { event: EventId(0) })..).take_while(|((a, _), _)| *a == agent).map(|((_, p), s)| (*p, *s)).collect();
        for (p, v) in public {
            if let Some(s) = self.by.get_mut(&(group, p)) {
                match v {
                    1 => s.public_support -= 1,
                    -1 => s.public_oppose -= 1,
                    _ => {}
                }
            }
        }
    }

    pub fn get(&self, group: GroupId, prop: Prop) -> Summary {
        self.by.get(&(group, prop)).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_memberships_count_once_per_group_and_unaware_stay_out() {
        let mut s = Summaries::default();
        let (house, town) = (GroupId(1), GroupId(2));
        let p = Prop::FireOccurred { event: EventId(1) };
        // The same person in a household and the town, revised three times.
        for conf in [0.3, 0.7, 0.9] {
            s.on_belief(AgentId(1), &[house, town], p, conf);
        }
        s.on_belief(AgentId(2), &[town], p, 0.1);
        assert_eq!(s.get(town, p).aware(), 2);
        assert_eq!(s.get(house, p).aware(), 1);
        assert_eq!(s.get(town, p).buckets, [1, 0, 0, 0, 1]);
        s.on_public(AgentId(1), &[house, town], p, 1);
        s.on_public(AgentId(1), &[house, town], p, 1);
        assert_eq!(s.get(town, p).public_support, 1);
        s.on_leave(AgentId(1), town);
        assert_eq!(s.get(town, p).aware(), 1);
        assert_eq!(s.get(town, p).public_support, 0);
    }
}
