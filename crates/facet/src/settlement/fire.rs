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
        // Perception, from where people actually stand.
        let c = self.config.clone();
        let everyone: Vec<Agent> = self.agents.values().filter(|a| a.active()).cloned().collect();
        let mut at_scene: Vec<(f32, AgentId)> = everyone.iter().filter(|a| dist(a.pos, center) <= c.scene_radius).map(|a| (dist(a.pos, center), a.id)).collect();
        at_scene.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let at_scene: Vec<AgentId> = at_scene.into_iter().map(|x| x.1).collect();
        let actor = truth.cause.and_then(|x| everyone.iter().find(|a| a.id == x)).filter(|a| dist(a.pos, center) <= c.scene_radius).cloned();
        let mut alarm_by: Option<(f32, AgentId, EvidenceId)> = None;
        for o in self.nearby(center, c.smoke_radius) {
            let Some(me) = everyone.iter().find(|a| a.id == o).cloned() else { continue };
            let d = dist(me.pos, center);
            if d > c.smoke_radius {
                continue;
            }
            let sight = if d <= c.flames_radius { Sight::Flames } else { Sight::Smoke };
            let seen = self.new_evidence(EvidenceKind::Observation, Observation::FireSeen { event: fire, place, sight }, fire, place, Visibility::Witness(o));
            let mut xs: Vec<ExposureId> = self.expose(o, Item::Evidence(seen), Channel::Perception, None, None).into_iter().collect();
            if sight == Sight::Flames {
                let rank = if me.has(Role::Guard) { d - 100.0 } else { d };
                if alarm_by.is_none_or(|(r, _, _)| rank < r) {
                    alarm_by = Some((rank, o, seen));
                }
            }
            // Who was standing at the scene.
            if d <= c.scene_radius * 1.6 {
                // In a crowd one notes a few people, the nearest to the fire.
                for &w in at_scene.iter().filter(|w| **w != o).take(SCENE_NOTICE) {
                    let ev = self.new_evidence(EvidenceKind::Observation, Observation::PersonSeen { who: w, place, event: fire, minutes: 0, at_scene: true }, fire, place, Visibility::Witness(o));
                    xs.extend(self.expose(o, Item::Evidence(ev), Channel::Perception, None, None));
                }
                // Who had been there in the last half hour and left.
                let earlier: Vec<(AgentId, SimTime)> = self.visits.get(&place).into_iter().flatten().filter(|(w, _, left)| *w != o && left.is_some_and(|l| self.now.since(l) <= 30 * MINUTE)).map(|(w, _, l)| (*w, l.unwrap())).collect();
                let here_since = self.visits.get(&place).into_iter().flatten().filter(|(w, _, left)| *w == o && left.is_none()).map(|(_, a, _)| *a).min();
                for (w, left) in earlier.into_iter().take(SCENE_NOTICE / 2) {
                    if here_since.is_some_and(|s| s <= left) {
                        let minutes = -(self.now.since(left) / MINUTE) as i32;
                        let ev = self.new_evidence(EvidenceKind::Observation, Observation::PersonSeen { who: w, place, event: fire, minutes, at_scene: true }, fire, place, Visibility::Witness(o));
                        xs.extend(self.expose(o, Item::Evidence(ev), Channel::Perception, None, None));
                    }
                }
            }
            // The act itself, only from a few meters.
            if let Some(x) = &actor
                && x.id != o
                && dist(me.pos, x.pos) <= c.act_radius
            {
                let ev = self.new_evidence(EvidenceKind::Observation, Observation::ActSeen { who: x.id, event: fire, deliberate: truth.deliberate }, fire, place, Visibility::Witness(o));
                xs.extend(self.expose(o, Item::Evidence(ev), Channel::Perception, None, None));
            }
            let s = format!("Saw {} at the {}.", if sight == Sight::Flames { "the granary burn" } else { "smoke" }, self.graph.name(place));
            self.episode(o, Topic::Fire, at_scene.iter().copied().take(SCENE_NOTICE).collect(), vec![fire], xs, s, if sight == Sight::Flames { 0.9 } else { 0.6 });
        }
        // People together elsewhere see each other there (alibis).
        for me in everyone.iter().filter(|a| dist(a.pos, center) > c.scene_radius) {
            let Some(here) = self.graph.at_pos(me.pos) else { continue };
            let mut with: Vec<&Agent> = everyone.iter().filter(|b| b.id != me.id && dist(b.pos, me.pos) <= 10.0 && dist(b.pos, center) > c.scene_radius).collect();
            with.sort_by(|a, b| dist(a.pos, me.pos).total_cmp(&dist(b.pos, me.pos)).then(a.id.cmp(&b.id)));
            for b in with.into_iter().take(6) {
                let ev = self.new_evidence(EvidenceKind::Observation, Observation::PersonSeen { who: b.id, place: here, event: fire, minutes: 0, at_scene: false }, fire, here, Visibility::Witness(me.id));
                self.expose(me.id, Item::Evidence(ev), Channel::Perception, None, None);
            }
        }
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
        if let Some((_, by, seen)) = alarm_by {
            self.schedule(self.now.plus(5 * MINUTE), Due::Alarm { fire, by, evidence: seen });
        }
        // Those in the hazard react at once.
        for a in everyone.iter().filter(|a| dist(a.pos, center) <= c.hazard_radius * 1.5) {
            self.schedule(self.now, Due::Wake(a.id));
            if let Some(ag) = self.agents.get_mut(&a.id) {
                ag.travel = None;
            }
            self.moving.remove(&a.id);
        }
        self.bump_version("fire".into());
    }

    /// Someone who saw the flames raises the alarm at the meeting point:
    /// their own report, announced for the town.
    pub(crate) fn alarm(&mut self, fire: EventId, by: AgentId, evidence: EvidenceId) {
        if !self.agents.get(&by).is_some_and(|a| a.active()) {
            return;
        }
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
