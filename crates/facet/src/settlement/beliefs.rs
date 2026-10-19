//! Deterministic belief revision with provenance families.
//!
//! For each person and proposition: a prior score plus signed contributions,
//! one per independent provenance [`Family`]. The bounded total maps to a
//! confidence in 0..1 through a logistic curve. Every change is saved as a
//! [`BeliefRevision`] holding its inputs and the revision before it.
//!
//! The rule is a game mechanic (configurable weights, explainable changes),
//! not a model of human psychology:
//!
//! - strength = what the content shows (the rule table, [`supports`]) ×
//!   how directly it was received (own eyes, shown, told, retold) × trust
//!   in the source for honesty and competence (from the holder's own
//!   relationships, never from hidden truth);
//! - retellings of one account share its family: the family contributes its
//!   strongest version of its latest stance once, so ten retellings are one
//!   contribution, and a correction from the same root replaces it;
//! - a claim the holder believes false (`Prop::TestimonyFalse`) contributes
//!   nothing; the exposure stays on record;
//! - a generalization (a group is dangerous) is a separate proposition fed
//!   by a `Family::Derived` contribution from the holder's own beliefs; it
//!   never feeds back into them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ids::*;
use super::knowledge::*;
use super::world::Disposition;

/// Tunable rule weights (log-odds units).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeliefConfig {
    pub flames: f32,
    pub smoke: f32,
    pub seen_at_scene: f32,
    /// "Near it" toward "did it": scaled up by distrust of outsiders.
    pub near_suspicion: f32,
    pub alibi: f32,
    pub act_seen: f32,
    pub own_act: f32,
    pub lantern_deliberate: f32,
    pub lantern_owner: f32,
    pub flask_cause: f32,
    pub flask_deliberate: f32,
    pub assertion: f32,
    pub story_contradicted: f32,
    /// Total score is clamped to ±this before the logistic.
    pub bound: f32,
    /// A claim the holder believes false at or above this is discredited.
    pub discredit: f32,
    /// Revisions smaller than this are not recorded.
    pub epsilon: f32,
}

impl Default for BeliefConfig {
    fn default() -> Self {
        Self {
            flames: 4.0,
            smoke: 2.5,
            seen_at_scene: 3.0,
            near_suspicion: 0.9,
            alibi: 2.5,
            act_seen: 4.0,
            own_act: 6.0,
            lantern_deliberate: 1.5,
            lantern_owner: 1.2,
            flask_cause: 2.0,
            flask_deliberate: 2.0,
            assertion: 2.0,
            story_contradicted: 3.0,
            bound: 6.0,
            discredit: 0.7,
            epsilon: 0.005,
        }
    }
}

/// Who the holder takes a named person to be (for outsider-sensitive rules).
pub trait PeopleView {
    /// Is `who` an outsider to `holder`?
    fn outsider(&self, holder: AgentId, who: AgentId) -> bool;
}

/// The holder's trust in people, from their own relationship records.
pub trait TrustView {
    fn honesty(&self, of: AgentId) -> f32;
    fn competence(&self, of: AgentId) -> f32;
    fn affection(&self, of: AgentId) -> f32;
}

pub fn prior(prop: &Prop, d: &Disposition) -> f32 {
    match prop {
        Prop::FireOccurred { .. } => -2.0,
        Prop::Present { .. } => -1.5,
        Prop::Caused { .. } => -2.5,
        Prop::Deliberate { .. } => -1.0,
        Prop::BelongsTo { .. } => 0.0,
        Prop::TestimonyFalse { .. } => -1.5,
        Prop::GroupDangerous { .. } => -2.0 + 1.0 * d.outsiders,
        Prop::EscortInForce => -2.0,
    }
}

pub fn logistic(score: f32) -> f32 {
    1.0 / (1.0 + (-score).exp())
}

/// What a piece of content shows, before any trust or route discount:
/// (proposition, signed base weight, rule name). `holder` is who holds
/// it; `issuer` who first reported it (the holder for their own eyes).
pub fn supports(content: &Observation, holder: AgentId, issuer: AgentId, d: &Disposition, people: &dyn PeopleView, c: &BeliefConfig) -> Vec<(Prop, f32, &'static str)> {
    let mut out = Vec::new();
    match *content {
        Observation::FireSeen { event, sight, .. } => {
            out.push((Prop::FireOccurred { event }, if sight == Sight::Flames { c.flames } else { c.smoke }, "saw the fire"));
        }
        Observation::PersonSeen { who, event, minutes, at_scene, .. } => {
            if at_scene && (-25..=20).contains(&minutes) {
                out.push((Prop::Present { who, event }, c.seen_at_scene, "seen at the scene"));
                // Being near is not doing; distrust of outsiders makes it count for more.
                if (-25..=2).contains(&minutes) {
                    let k = if people.outsider(holder, who) { 0.4 + d.outsiders.max(0.0) } else { 0.25 };
                    out.push((Prop::Caused { who, event }, c.near_suspicion * k, "was near when it started"));
                }
            } else if !at_scene && (-5..=5).contains(&minutes) {
                out.push((Prop::Present { who, event }, -c.alibi, "seen elsewhere"));
                out.push((Prop::Caused { who, event }, -c.alibi, "seen elsewhere when it started"));
            }
        }
        Observation::ActSeen { who, event, deliberate } => {
            out.push((Prop::Present { who, event }, c.seen_at_scene, "seen starting it"));
            out.push((Prop::Caused { who, event }, c.act_seen, "seen starting it"));
            out.push((Prop::Deliberate { event }, if deliberate { c.act_seen } else { -c.act_seen * 0.75 }, "how it was started"));
            out.push((Prop::FireOccurred { event }, c.flames, "seen starting it"));
        }
        Observation::OwnAct { event, deliberate } => {
            out.push((Prop::Caused { who: issuer, event }, c.own_act, "did it"));
            out.push((Prop::Deliberate { event }, if deliberate { c.own_act } else { -c.own_act }, "did it"));
            out.push((Prop::FireOccurred { event }, c.own_act, "did it"));
        }
        Observation::Found { event, trace, .. } => match trace {
            Trace::SmashedLantern { owner } => {
                out.push((Prop::Deliberate { event }, -c.lantern_deliberate, "a smashed granary lantern"));
                out.push((Prop::Caused { who: owner, event }, c.lantern_owner, "their lantern"));
                out.push((Prop::FireOccurred { event }, c.flames, "the scorched granary"));
            }
            Trace::MarkedFlask { mark } => {
                out.push((Prop::Caused { who: mark, event }, c.flask_cause, "a flask with their mark"));
                out.push((Prop::Deliberate { event }, c.flask_deliberate, "an oil flask by the wall"));
                out.push((Prop::FireOccurred { event }, c.flames, "the scorched granary"));
            }
            Trace::Ashes => out.push((Prop::FireOccurred { event }, c.flames, "the ashes")),
        },
        Observation::Asserts { prop, stance } => {
            out.push((prop, if stance { c.assertion } else { -c.assertion }, "said so"));
        }
    }
    out
}

/// How an item reached its holder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    /// Own eyes, or found it oneself.
    Direct,
    /// Physical evidence shown by someone.
    Shown { by: AgentId },
    /// A claim told by its issuer, or relayed by someone else.
    Told { issuer: AgentId, by: Option<AgentId> },
}

/// One held item, indexed for evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub exposure: ExposureId,
    pub seq: Seq,
    pub item: Item,
    pub family: Family,
    pub route: Route,
    /// The claim it is (for discrediting), if a claim.
    pub claim: Option<ClaimId>,
    /// Base supports from the rule table.
    pub base: Vec<(Prop, f32, String)>,
}

/// The route discount: 1 for one's own eyes.
pub fn route_factor(route: Route, d: &Disposition, trust: &dyn TrustView) -> f32 {
    match route {
        Route::Direct => 1.0,
        Route::Shown { by } => 0.7 + 0.3 * trust.honesty(by),
        Route::Told { issuer, by } => {
            let source = (2.0 * trust.honesty(issuer) - 0.4).clamp(0.0, 1.2) * (0.6 + 0.4 * trust.competence(issuer));
            let relay = by.filter(|b| *b != issuer).map_or(1.0, |b| 0.5 + 0.5 * trust.honesty(b));
            source * relay * (1.0 - 0.5 * d.skepticism)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contribution {
    pub family: Family,
    pub value: f32,
    /// The exposures behind it (all versions in the family).
    pub exposures: Vec<ExposureId>,
    pub rule: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeliefState {
    pub prior: f32,
    pub score: f32,
    pub confidence: f32,
    pub contributions: Vec<Contribution>,
    pub revision: Option<RevisionId>,
    /// How many distinct people have repeated it to them, as a bounded
    /// pressure (0..1). Separate from evidential confidence.
    pub pressure: f32,
    /// Families that are discredited for this holder (kept for display).
    pub discounted: Vec<Family>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevisionReason {
    /// A new delivery.
    Exposure(ExposureId),
    /// Trust in a source changed.
    Trust(AgentId),
    /// A claim came to be believed false.
    Discredited(ClaimId),
    /// A belief it is derived from changed.
    Derived,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeliefRevision {
    pub id: RevisionId,
    pub agent: AgentId,
    pub prop: Prop,
    /// None: the first revision (from unaware).
    pub before: Option<f32>,
    pub after: f32,
    pub prior: f32,
    pub contributions: Vec<Contribution>,
    pub reason: RevisionReason,
    pub previous: Option<RevisionId>,
    pub at: SimTime,
    pub seq: Seq,
}

/// Evaluate one proposition from held items. `discredited(claim)` says
/// whether the holder takes that claim to be false; `derived` supplies
/// any generalization contributions.
pub fn evaluate(prop: &Prop, held: &[Held], d: &Disposition, trust: &dyn TrustView, discredited: &dyn Fn(ClaimId) -> bool, derived: Vec<Contribution>, c: &BeliefConfig) -> (f32, f32, Vec<Contribution>, Vec<Family>) {
    evaluate_with(prop, held, &[], d, trust, discredited, derived, c)
}

/// `evaluate` over the person's holdings plus `extra` synthetic items.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_with(prop: &Prop, held: &[Held], extra: &[Held], d: &Disposition, trust: &dyn TrustView, discredited: &dyn Fn(ClaimId) -> bool, derived: Vec<Contribution>, c: &BeliefConfig) -> (f32, f32, Vec<Contribution>, Vec<Family>) {
    let prior = prior(prop, d);
    // Per family: the latest stance, then its strongest version.
    let mut families: BTreeMap<Family, Vec<(Seq, f32, ExposureId, &str)>> = BTreeMap::new();
    let mut discounted = Vec::new();
    for h in held.iter().chain(extra) {
        for (p, base, rule) in &h.base {
            if p != prop {
                continue;
            }
            if h.claim.is_some_and(discredited) {
                if !discounted.contains(&h.family) {
                    discounted.push(h.family);
                }
                continue;
            }
            let v = base * route_factor(h.route, d, trust);
            families.entry(h.family).or_default().push((h.seq, v, h.exposure, rule));
        }
    }
    let mut contributions = Vec::new();
    for (family, mut items) in families {
        items.sort_by_key(|i| i.0);
        let latest = items.last().map(|i| i.1.signum()).unwrap_or(0.0);
        let best = items.iter().filter(|i| i.1.signum() == latest).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()).then(a.0.cmp(&b.0)));
        if let Some(best) = best {
            contributions.push(Contribution { family, value: best.1, exposures: items.iter().map(|i| i.2).collect(), rule: best.3.to_string() });
        }
    }
    contributions.extend(derived);
    let score = (prior + contributions.iter().map(|c| c.value).sum::<f32>()).clamp(-c.bound, c.bound);
    (score, logistic(score), contributions, discounted)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat(f32);
    impl TrustView for Flat {
        fn honesty(&self, _: AgentId) -> f32 {
            self.0
        }
        fn competence(&self, _: AgentId) -> f32 {
            0.5
        }
        fn affection(&self, _: AgentId) -> f32 {
            0.0
        }
    }

    fn told(n: u32, family: Family, prop: Prop, base: f32, issuer: u32, by: u32) -> Held {
        Held {
            exposure: ExposureId(n),
            seq: Seq(n as u64),
            item: Item::Claim(ClaimId(n)),
            family,
            route: Route::Told { issuer: AgentId(issuer), by: Some(AgentId(by)) },
            claim: Some(ClaimId(100)),
            base: vec![(prop, base, "said so".into())],
        }
    }

    #[test]
    fn ten_retellings_are_one_contribution_and_independent_witnesses_add() {
        let prop = Prop::Caused { who: AgentId(9), event: EventId(1) };
        let d = Disposition::default();
        let c = BeliefConfig::default();
        let root = Family::Evidence(EvidenceId(1));
        // Relayed once, and relayed by ten different people.
        let once = vec![told(1, root, prop, 3.0, 2, 3)];
        let retold: Vec<Held> = (1..=10).map(|n| told(n, root, prop, 3.0, 2, 2 + n)).collect();
        let none = |_| false;
        let (s1, _, c1, _) = evaluate(&prop, &once, &d, &Flat(0.7), &none, vec![], &c);
        let (s10, _, c10, _) = evaluate(&prop, &retold, &d, &Flat(0.7), &none, vec![], &c);
        assert_eq!(c1.len(), 1);
        assert_eq!(c10.len(), 1, "one root, one contribution");
        assert_eq!(c10[0].exposures.len(), 10, "every retelling stays on record");
        assert!((s10 - s1).abs() < 1e-5);
        // A second, independent witness does add.
        let mut two = once.clone();
        two.push(told(11, Family::Evidence(EvidenceId(2)), prop, 3.0, 3, 3));
        let (s2, _, c2, _) = evaluate(&prop, &two, &d, &Flat(0.7), &none, vec![], &c);
        assert_eq!(c2.len(), 2);
        assert!(s2 > s1 + 0.5);
    }

    #[test]
    fn a_correction_from_the_same_root_replaces_it_and_a_discredited_claim_counts_for_nothing() {
        let prop = Prop::Deliberate { event: EventId(1) };
        let d = Disposition::default();
        let c = BeliefConfig::default();
        let root = Family::Evidence(EvidenceId(1));
        let held = vec![told(1, root, prop, 3.0, 2, 2), told(2, root, prop, -2.0, 2, 2)];
        let (_, _, contrib, _) = evaluate(&prop, &held, &d, &Flat(0.7), &|_| false, vec![], &c);
        assert_eq!(contrib.len(), 1);
        assert!(contrib[0].value < 0.0, "the latest stance of the account wins");
        let (score, _, contrib, discounted) = evaluate(&prop, &held, &d, &Flat(0.7), &|_| true, vec![], &c);
        assert!(contrib.is_empty() && discounted == vec![root]);
        assert_eq!(score, prior(&prop, &d));
    }

    #[test]
    fn trust_in_the_source_scales_testimony_but_not_ones_own_eyes() {
        let d = Disposition::default();
        let low = route_factor(Route::Told { issuer: AgentId(1), by: None }, &d, &Flat(0.2));
        let high = route_factor(Route::Told { issuer: AgentId(1), by: None }, &d, &Flat(0.9));
        assert!(high > low);
        assert_eq!(route_factor(Route::Direct, &d, &Flat(0.0)), 1.0);
    }
}
