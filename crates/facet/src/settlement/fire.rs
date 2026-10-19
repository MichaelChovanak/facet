//! The scripted granary fire: a controlled scenario event with a defined
//! stock loss, a temporary hazard, perception by whoever was placed to see
//! it, physical traces to find, the alarm, messengers, and (in one
//! fixture) a knowingly false accusation.
//!
//! The hidden cause goes only into the event's privileged field and the
//! private `Truth`. What each person comes to hold is what their position
//! let them perceive: flames up close, smoke from afar, who was standing
//! at the scene, who was with them elsewhere, and (only within a few
//! meters) the act itself.

use super::economy::*;
use super::events::*;
use super::ids::*;
use super::knowledge::*;
use super::scenario::Fixture;
use super::sim::*;
use super::world::*;

/// How many people at the scene one observer notes (a crowd is not a list).
pub const SCENE_NOTICE: usize = 8;
/// People perceiving the fire per unit of work.
pub const PERCEIVE_CHUNK: usize = 64;

impl Sim {
    pub(crate) fn start_fire(&mut self) {
        if !self.receipts.insert("fire".into()) {
            return;
        }
        let Some(spec) = self.fire.spec.clone() else { return };
        let place = self.places[spec.place];
        let center = self.graph.pos(place);
        let truth = self.privileged_truth().clone();
        let fire = self.event(
            EventKind::Fire,
            vec![],
            Some(place),
            "the granary caught fire",
            None,
            Some(Privileged { fixture: truth.fixture.clone(), cause: truth.cause, deliberate: truth.deliberate, note: truth.note.clone() }),
        );
        self.fire.event = Some(fire);
        self.fire.place = Some(place);
        // The loss.
        if let Some(town) = self.town_owner() {
            let lost = (self.ledger.balance(town, Good::Grain) as f32 * spec.loss).round() as i64;
            if lost > 0 {
                let (tx, seq) = (self.ids.tx(), self.ids.seq());
                if let Ok(t) = self.ledger.commit(tx, TxKind::Fire, vec![Leg { from: town, to: Owner::Destroyed, good: Good::Grain, qty: lost }], "fire-loss".into(), vec![], self.now, seq) {
                    let t = t.clone();
                    self.push(Change::Tx(t));
                    self.bump_version(format!("stock:{town:?}"));
                }
                self.fire.grain_lost = lost;
            }
        }
        self.hazards.push(Hazard { place, center, radius: self.config.hazard_radius, until: self.now.plus(self.config.hazard_minutes * MINUTE), event: fire });
        // Perception, from where people actually stand at this moment:
        // snapshot it, then perceive a bounded chunk of people per unit of
        // work (the first chunk now). A widely witnessed event still costs
        // a delivery per witness; it just doesn't all land in one step.
        let c = self.config.clone();
        let people: Vec<(AgentId, [f32; 2], bool)> = self.agents.values().filter(|a| a.active()).map(|a| (a.id, a.pos, a.has(Role::Guard))).collect();
        let mut at_scene: Vec<(f32, AgentId)> = people.iter().filter(|p| dist(p.1, center) <= c.scene_radius).map(|p| (dist(p.1, center), p.0)).collect();
        at_scene.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let actor = truth.cause.and_then(|x| people.iter().find(|p| p.0 == x)).filter(|p| dist(p.1, center) <= c.scene_radius).map(|p| (p.0, p.1));
        let earlier: Vec<(AgentId, SimTime)> = self.visits.get(&place).into_iter().flatten().filter(|(_, _, left)| left.is_some_and(|l| self.now.since(l) <= 30 * MINUTE)).map(|(w, _, l)| (*w, l.unwrap())).collect();
        let here_since: Vec<(AgentId, SimTime)> = self.visits.get(&place).into_iter().flatten().filter(|(_, _, left)| left.is_none()).map(|(w, a, _)| (*w, *a)).collect();
        // The alarm: a guard who saw the flames, else whoever was nearest.
        let alarm_by = people
            .iter()
            .filter(|p| dist(p.1, center) <= c.flames_radius)
            .min_by(|a, b| {
                let rank = |p: &(AgentId, [f32; 2], bool)| dist(p.1, center) - if p.2 { 100.0 } else { 0.0 };
                rank(a).total_cmp(&rank(b)).then(a.0.cmp(&b.0))
            })
            .map(|p| p.0);
        self.fire.snapshot = Some(FireSnapshot { fire, place, center, at: self.now, people, at_scene: at_scene.into_iter().map(|x| x.1).collect(), actor, deliberate: truth.deliberate, earlier, here_since });
        self.perceive(0);
        // The actor remembers their own act (wherever they were).
        if let Some(x) = truth.cause.filter(|x| self.agents.get(x).is_some_and(|a| a.alive())) {
            let ev = self.new_evidence(EvidenceKind::Observation, Observation::OwnAct { event: fire, deliberate: truth.deliberate }, fire, place, Visibility::Witness(x));
            self.expose(x, Item::Evidence(ev), Channel::Perception, None, None);
        }
        // Traces to find once the flames are out.
        let from = self.now.plus(30 * MINUTE);
        let onsite = Visibility::OnSite { place, from };
        self.new_evidence(EvidenceKind::Physical, Observation::Found { event: fire, place, trace: Trace::Ashes }, fire, place, onsite);
        match spec.fixture {
            Fixture::Accident { actor } | Fixture::FalseAccusation { actor, .. } => {
                let owner = self.roster[actor];
                self.new_evidence(EvidenceKind::Physical, Observation::Found { event: fire, place, trace: Trace::SmashedLantern { owner } }, fire, place, onsite);
            }
            Fixture::Arson { arsonist } => {
                let mark = self.roster[arsonist];
                self.new_evidence(EvidenceKind::Physical, Observation::Found { event: fire, place, trace: Trace::MarkedFlask { mark } }, fire, place, onsite);
                // The arsonist slips away before the day is out.
                self.schedule(self.now.plus(45 * MINUTE), Due::Depart(mark));
            }
        }
        if let Fixture::FalseAccusation { after, .. } = spec.fixture {
            self.schedule(self.now.plus(after * MINUTE), Due::Accusation { fire });
        }
        if let Some(by) = alarm_by {
            self.schedule(self.now.plus(5 * MINUTE), Due::Alarm { fire, by });
        }
        // Those in the hazard react at once.
        let close: Vec<AgentId> = self.fire.snapshot.as_ref().unwrap().people.iter().filter(|p| dist(p.1, center) <= c.hazard_radius * 1.5).map(|p| p.0).collect();
        for a in close {
            self.schedule(self.now, Due::Wake(a));
            if let Some(ag) = self.agents.get_mut(&a) {
                ag.travel = None;
            }
            self.moving.remove(&a);
        }
        self.bump_version("fire".into());
    }

    /// The next chunk of people perceives the fire, from the snapshot.
    pub(crate) fn perceive(&mut self, from: usize) {
        let Some(snap) = self.fire.snapshot.clone() else { return };
        let c = self.config.clone();
        let (fire, place, center, at) = (snap.fire, snap.place, snap.center, snap.at);
        let end = (from + PERCEIVE_CHUNK).min(snap.people.len());
        let grid = Buckets::from_points(16.0, snap.people.iter().map(|p| (p.0, p.1)));
        let pos: std::collections::BTreeMap<AgentId, [f32; 2]> = snap.people.iter().map(|p| (p.0, p.1)).collect();
        let since: std::collections::BTreeMap<AgentId, SimTime> = snap.here_since.iter().copied().collect();
        let ev = |s: &mut Sim, content: Observation, place: LocationId, o: AgentId, p: [f32; 2]| s.new_evidence_at(EvidenceKind::Observation, content, fire, place, Visibility::Witness(o), at, Some(p));
        for &(o, p, _) in &snap.people[from..end] {
            if !self.agents.get(&o).is_some_and(|a| a.alive()) {
                continue;
            }
            let d = dist(p, center);
            let mut xs: Vec<ExposureId> = Vec::new();
            if d <= c.smoke_radius {
                let sight = if d <= c.flames_radius { Sight::Flames } else { Sight::Smoke };
                let seen = ev(self, Observation::FireSeen { event: fire, place, sight }, place, o, p);
                xs.extend(self.expose(o, Item::Evidence(seen), Channel::Perception, None, None));
                // Who was standing at the scene (a few, in a crowd).
                if d <= c.scene_radius * 1.6 {
                    for &w in snap.at_scene.iter().filter(|w| **w != o).take(SCENE_NOTICE) {
                        let e = ev(self, Observation::PersonSeen { who: w, place, event: fire, minutes: 0, at_scene: true }, place, o, p);
                        xs.extend(self.expose(o, Item::Evidence(e), Channel::Perception, None, None));
                    }
                    // Who had been there and left, if they were there to see it.
                    if let Some(s) = since.get(&o) {
                        for &(w, left) in snap.earlier.iter().filter(|(w, l)| *w != o && *s <= *l).take(SCENE_NOTICE / 2) {
                            let minutes = -(at.since(left) / MINUTE) as i32;
                            let e = ev(self, Observation::PersonSeen { who: w, place, event: fire, minutes, at_scene: true }, place, o, p);
                            xs.extend(self.expose(o, Item::Evidence(e), Channel::Perception, None, None));
                        }
                    }
                }
                // The act itself, only from a few meters.
                if let Some((x, xp)) = snap.actor
                    && x != o
                    && dist(p, xp) <= c.act_radius
                {
                    let e = ev(self, Observation::ActSeen { who: x, event: fire, deliberate: snap.deliberate }, place, o, p);
                    xs.extend(self.expose(o, Item::Evidence(e), Channel::Perception, None, None));
                }
                let text = format!("Saw {} at the {}.", if sight == Sight::Flames { "the granary burn" } else { "smoke" }, self.graph.name(place));
                self.episode(o, Topic::Fire, snap.at_scene.iter().copied().take(SCENE_NOTICE).collect(), vec![fire], xs, text, if sight == Sight::Flames { 0.9 } else { 0.6 });
            }
            // People together elsewhere see each other there (alibis).
            if d > c.scene_radius
                && let Some(here) = self.graph.at_pos(p)
            {
                let mut with: Vec<(f32, AgentId)> = grid.near(p, 10.0).into_iter().filter(|b| *b != o).filter_map(|b| pos.get(&b).map(|bp| (dist(*bp, p), b, *bp))).filter(|(dd, _, bp)| *dd <= 10.0 && dist(*bp, center) > c.scene_radius).map(|(dd, b, _)| (dd, b)).collect();
                with.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                for (_, b) in with.into_iter().take(6) {
                    let e = ev(self, Observation::PersonSeen { who: b, place: here, event: fire, minutes: 0, at_scene: false }, here, o, p);
                    self.expose(o, Item::Evidence(e), Channel::Perception, None, None);
                }
            }
        }
        if end < snap.people.len() {
            // The rest in the next steps (bounded work per step).
            self.schedule(self.now.plus(1), Due::Perceive { from: end });
        }
    }

    /// Someone who saw the flames raises the alarm at the meeting point:
    /// their own report, announced for the town.
    pub(crate) fn alarm(&mut self, fire: EventId, by: AgentId) {
        if !self.agents.get(&by).is_some_and(|a| a.active()) {
            return;
        }
        let Some(evidence) = self.held.get(&by).into_iter().flatten().find_map(|h| match h.item {
            Item::Evidence(e) if matches!(self.evidence[&e].content, Observation::FireSeen { event, .. } if event == fire) => Some(e),
            _ => None,
        }) else {
            return;
        };
        let claim = self.testimony_for(by, evidence);
        let place = self.graph.first_of(LocationKind::Council);
        let e = self.event(EventKind::Alarm, vec![by], place, "raised the alarm", Some(fire), None);
        if let Some(t) = self.town {
            self.groups.get_mut(&t).unwrap().feed.push(super::groups::FeedItem { at: self.now, item: Item::Claim(claim), issuer: by, event: e });
        }
        self.say(by, self.at_place(place), "Fire! The granary is burning!".into(), None);
        let town = self.town;
        self.announce(claim, by, town, e);
    }

    /// The false-accusation fixture: the liar claims to have seen the
    /// accused set the fire, to whoever is near them.
    pub(crate) fn accusation(&mut self, fire: EventId) {
        let truth = self.privileged_truth().clone();
        let (Some(liar), Some(accused)) = (truth.liar, truth.accused) else { return };
        if !self.agents.get(&liar).is_some_and(|a| a.active()) {
            return;
        }
        let place = self.fire.place.unwrap();
        let at = self.journal.iter().find(|e| e.id == fire).map_or(self.now, |e| e.at);
        let words = format!("I saw {} set the granary alight with my own eyes!", self.name(accused));
        let claim = self.new_claim(liar, Observation::ActSeen { who: accused, event: fire, deliberate: true }, None, None, Some((place, at)), Some(words.clone()), vec![]);
        self.set_false_claim(claim);
        let here = self.agents[&liar].pos;
        let node = self.agents[&liar].node;
        let e = self.event(EventKind::Accusation { claim }, vec![liar, accused], Some(node), "made an accusation", Some(fire), None);
        let listeners: Vec<AgentId> = self.agents.values().filter(|a| a.id != liar && a.active() && dist(a.pos, here) <= 12.0).map(|a| a.id).collect();
        self.say(liar, listeners.clone(), words, None);
        for l in &listeners {
            self.expose(*l, Item::Claim(claim), Channel::Conversation, Some(liar), None);
        }
        self.public(liar, Prop::Caused { who: accused, event: fire }, 1, super::groups::Audience::Gathering(node), listeners, e);
    }
}
