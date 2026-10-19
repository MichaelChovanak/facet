//! Directed relationships, changed only through a central table of bounded
//! effects. A's trust in B says nothing about B's trust in A.
//!
//! Every effect is keyed by its cause ([`EffectKey`]): applying the same
//! cause twice does nothing, so replaying a claim or retelling gossip never
//! repeats a penalty. "Level" effects follow a supported belief (suspecting
//! someone, believing their testimony false): they apply once when the
//! belief takes hold and are undone if it lets go.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::ids::*;
use super::world::Disposition;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Target {
    Agent(AgentId),
    Group(GroupId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub subject: AgentId,
    pub target: Target,
    /// 0..1
    pub honesty: f32,
    /// 0..1
    pub competence: f32,
    /// -1..1
    pub affection: f32,
    /// 0..1
    pub fear: f32,
    /// 0..1
    pub familiarity: f32,
    /// The effects that shaped it (indices into `Relationships::log`).
    pub support: Vec<usize>,
    pub updated: SimTime,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deltas {
    pub honesty: f32,
    pub competence: f32,
    pub affection: f32,
    pub fear: f32,
    pub familiarity: f32,
}

impl Deltas {
    fn neg(self) -> Self {
        Self { honesty: -self.honesty, competence: -self.competence, affection: -self.affection, fear: -self.fear, familiarity: -self.familiarity }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Effect {
    TradeCompleted,
    TradeRefused,
    PromiseMade,
    PromiseFulfilled,
    PromiseBroken,
    Attacked,
    /// Level: the subject believes the target started the fire.
    Suspects,
    /// Level: the subject believes the target's testimony was false.
    LieExposed,
    /// Talked (a routine contact).
    Talked,
    /// Met in person and exchanged names (once per pair).
    Introduced,
    /// Escorted under the escort rule (the trader's view of the guard and town).
    Escorted,
}

/// The central effect table. All numbers are tunable game rules.
pub fn deltas(effect: Effect) -> Deltas {
    let d = |honesty, competence, affection, fear, familiarity| Deltas { honesty, competence, affection, fear, familiarity };
    match effect {
        Effect::TradeCompleted => d(0.02, 0.02, 0.04, 0.0, 0.05),
        Effect::TradeRefused => d(0.0, 0.0, -0.06, 0.0, 0.0),
        Effect::PromiseMade => d(0.0, 0.0, 0.03, 0.0, 0.05),
        Effect::PromiseFulfilled => d(0.12, 0.05, 0.1, 0.0, 0.05),
        Effect::PromiseBroken => d(-0.15, -0.05, -0.12, 0.0, 0.0),
        Effect::Attacked => d(-0.2, 0.0, -0.5, 0.45, 0.05),
        Effect::Suspects => d(-0.25, 0.0, -0.3, 0.15, 0.0),
        Effect::LieExposed => d(-0.35, 0.0, -0.15, 0.0, 0.0),
        Effect::Talked => d(0.0, 0.0, 0.01, 0.0, 0.02),
        Effect::Introduced => d(0.0, 0.0, 0.0, 0.0, 0.2),
        Effect::Escorted => d(0.0, 0.0, -0.03, 0.0, 0.0),
    }
}

/// What caused an effect, for dedup and the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Cause {
    Event(EventId),
    Tx(TxId),
    Commitment(CommitmentId),
    Claim(ClaimId),
    /// A belief about an event (suspicion over one fire).
    Belief(EventId),
    /// Meeting someone (once per pair).
    Met,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EffectKey {
    pub subject: AgentId,
    pub target: Target,
    pub effect: Effect,
    pub cause: Cause,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectRecord {
    pub key: EffectKey,
    pub deltas: Deltas,
    /// Undoing a level effect.
    pub undo: bool,
    pub at: SimTime,
    pub seq: Seq,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Relationships {
    #[serde(with = "crate::settlement::ids::pairs")]
    pub edges: BTreeMap<(AgentId, Target), Relationship>,
    /// One-shot effects already applied.
    pub applied: BTreeSet<EffectKey>,
    /// Level effects currently held.
    pub levels: BTreeSet<EffectKey>,
    pub log: Vec<EffectRecord>,
}

/// The defaults for someone with no record: strangers are a little less
/// trusted by those who distrust outsiders.
pub fn default_edge(subject: AgentId, target: Target, d: &Disposition, outsider: bool) -> Relationship {
    let honesty = if outsider { 0.5 - 0.15 * d.outsiders } else { 0.55 };
    Relationship { subject, target, honesty, competence: 0.5, affection: 0.0, fear: 0.0, familiarity: 0.0, support: vec![], updated: SimTime(0) }
}

fn bump(r: &mut Relationship, d: Deltas) {
    r.honesty = (r.honesty + d.honesty).clamp(0.0, 1.0);
    r.competence = (r.competence + d.competence).clamp(0.0, 1.0);
    r.affection = (r.affection + d.affection).clamp(-1.0, 1.0);
    r.fear = (r.fear + d.fear).clamp(0.0, 1.0);
    r.familiarity = (r.familiarity + d.familiarity).clamp(0.0, 1.0);
}

impl Relationships {
    pub fn get(&self, subject: AgentId, target: Target) -> Option<&Relationship> {
        self.edges.get(&(subject, target))
    }

    pub fn seed(&mut self, r: Relationship) {
        self.edges.insert((r.subject, r.target), r);
    }

    fn edge(&mut self, key: EffectKey, fallback: impl FnOnce() -> Relationship) -> &mut Relationship {
        self.edges.entry((key.subject, key.target)).or_insert_with(fallback)
    }

    /// A one-shot effect. False (and nothing changes) if this cause was
    /// already applied.
    pub fn apply(&mut self, key: EffectKey, now: SimTime, seq: Seq, fallback: impl FnOnce() -> Relationship) -> bool {
        if !self.applied.insert(key) {
            return false;
        }
        self.record(key, deltas(key.effect), false, now, seq, fallback);
        true
    }

    /// A level effect: on when its belief holds, off when it lets go. True
    /// if anything changed.
    pub fn set_level(&mut self, key: EffectKey, on: bool, now: SimTime, seq: Seq, fallback: impl FnOnce() -> Relationship) -> bool {
        let held = self.levels.contains(&key);
        if held == on {
            return false;
        }
        let d = deltas(key.effect);
        if on {
            self.levels.insert(key);
            self.record(key, d, false, now, seq, fallback);
        } else {
            self.levels.remove(&key);
            self.record(key, d.neg(), true, now, seq, fallback);
        }
        true
    }

    fn record(&mut self, key: EffectKey, d: Deltas, undo: bool, now: SimTime, seq: Seq, fallback: impl FnOnce() -> Relationship) {
        let index = self.log.len();
        self.log.push(EffectRecord { key, deltas: d, undo, at: now, seq });
        let r = self.edge(key, fallback);
        bump(r, d);
        r.support.push(index);
        r.updated = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_directed_bounded_and_applied_once_per_cause() {
        let mut rels = Relationships::default();
        let (a, b) = (AgentId(1), AgentId(2));
        let fresh = |s, t| default_edge(s, t, &Disposition::default(), false);
        let key = EffectKey { subject: a, target: Target::Agent(b), effect: Effect::PromiseBroken, cause: Cause::Commitment(CommitmentId(1)) };
        assert!(rels.apply(key, SimTime(0), Seq(1), || fresh(a, Target::Agent(b))));
        assert!(!rels.apply(key, SimTime(0), Seq(2), || fresh(a, Target::Agent(b))), "same cause twice: once");
        let ab = rels.get(a, Target::Agent(b)).unwrap().honesty;
        assert!(ab < 0.55);
        assert!(rels.get(b, Target::Agent(a)).is_none(), "B's view of A is untouched");
        // Level effects undo exactly.
        let lvl = EffectKey { effect: Effect::Suspects, cause: Cause::Belief(EventId(1)), ..key };
        for _ in 0..5 {
            rels.set_level(lvl, true, SimTime(0), Seq(3), || fresh(a, Target::Agent(b)));
        }
        let suspected = rels.get(a, Target::Agent(b)).unwrap().affection;
        rels.set_level(lvl, false, SimTime(0), Seq(4), || fresh(a, Target::Agent(b)));
        let cleared = rels.get(a, Target::Agent(b)).unwrap().affection;
        assert!(suspected < cleared);
        assert!((cleared - deltas(Effect::PromiseBroken).affection).abs() < 1e-5);
    }
}
