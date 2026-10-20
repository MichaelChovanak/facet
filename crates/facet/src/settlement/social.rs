//! Talking: routine contacts, sharing what one holds, testimony, template
//! speech and reasoning requests.
//!
//! A routine contact shares one salient item with one nearby known person
//! and needs no model call. What is shared is always something the speaker
//! actually holds (or issued); hearing it is an exposure, saying it is a
//! public position. Display text is written from the speaker's point of
//! view: people they don't know stay described, never named.

use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::relationships::{Cause, Effect};
use super::sim::*;
use super::world::*;

impl Sim {
    /// Words said aloud (attributed speech; not evidence).
    pub fn say(&mut self, speaker: AgentId, to: Vec<AgentId>, text: String, job: Option<JobId>) {
        self.push(Change::Speech { speaker, to, text, job });
    }

    /// A turn in a conversation between two people (order-free key).
    pub(crate) fn converse(&mut self, speaker: AgentId, other: AgentId, text: String) {
        // Talking face to face, people learn each other's names.
        if !self.knows(speaker, other) || !self.knows(other, speaker) {
            self.effect(speaker, other, Effect::Introduced, Cause::Met);
            self.effect(other, speaker, Effect::Introduced, Cause::Met);
        }
        let key = if speaker < other { (speaker, other) } else { (other, speaker) };
        let now = self.now;
        self.conversations.entry(key).or_default().turns.push(Turn { speaker, text, at: now });
        self.bump_version(format!("conv:{}:{}", key.0, key.1));
    }

    /// A talk with the player is over once they have walked away (or
    /// either is gone, or two hours pass in silence). The other person then
    /// remembers it, in the rules' words: who, where, and what the player
    /// said (never what the model had them say, which may be invented).
    pub(crate) fn close_talks(&mut self) {
        let Some(me) = self.player else { return };
        let over: Vec<(AgentId, usize)> = self
            .talks
            .iter()
            .filter(|(npc, _)| {
                let quiet = self.conversation(me, **npc).and_then(|c| c.turns.last()).is_none_or(|t| self.now.since(t.at) > 2 * HOUR);
                quiet || !self.agents.get(npc).is_some_and(|a| a.active()) || !self.near(me, **npc)
            })
            .map(|(n, s)| (*n, *s))
            .collect();
        for (npc, start) in over {
            self.talks.remove(&npc);
            if !self.agents.get(&npc).is_some_and(|a| a.alive()) {
                continue;
            }
            let Some(c) = self.conversation(me, npc) else { continue };
            let turns = &c.turns[start.min(c.turns.len())..];
            let Some(first) = turns.first().map(|t| t.at) else { continue };
            let lines: Vec<String> = turns.iter().filter(|t| t.speaker == me).map(|t| {
                let mut l: String = t.text.chars().take(80).collect();
                if t.text.chars().count() > 80 {
                    l.push_str("...");
                }
                format!("\"{l}\"")
            }).collect();
            let shown = lines.len().min(3);
            let said = lines[lines.len() - shown..].join(", ");
            let more = if lines.len() > shown { format!(" (and {} more)", lines.len() - shown) } else { String::new() };
            let topic = if super::context::trade_talk(self, npc, me) { Topic::Trade } else { Topic::Smalltalk };
            let place = self.agents[&npc].node;
            let summary = format!("Talked with {} at the {}. They said: {said}{more}.", self.called(npc, me), self.graph.name(place));
            let id = self.ids.episode();
            let e = Episode { id, owner: npc, from: first, to: self.now, place, topic, people: vec![me], events: vec![], exposures: vec![], summary, importance: 0.3, commitments: vec![], reflected: None };
            self.episodes.entry(npc).or_default().push(e.clone());
            self.push(Change::Episode(e));
        }
    }

    pub fn conversation(&self, a: AgentId, b: AgentId) -> Option<&Conversation> {
        self.conversations.get(&if a < b { (a, b) } else { (b, a) })
    }

    /// Ask for reasoning (the scheduler decides if and when).
    pub fn request(&mut self, actor: AgentId, kind: JobKind, topic: JobTopic, consequence: f32, urgency: f32, novelty: f32) -> JobId {
        let id = self.ids.job();
        let seq = self.ids.seq();
        let j = JobRequest { id, actor, kind, topic, created: self.now, seq, consequence, urgency, novelty };
        self.jobs.insert(id, j.clone());
        self.push(Change::Job(j));
        id
    }

    // ── Describing things, from a viewer's point of view ────────────────

    pub fn describe(&self, viewer: AgentId, content: &Observation) -> String {
        let place = |l: LocationId| self.graph.name(l).to_string();
        let who = |a: AgentId| self.called(viewer, a);
        match *content {
            Observation::FireSeen { place: p, sight: Sight::Flames, .. } => format!("flames at the {}", place(p)),
            Observation::FireSeen { place: p, sight: Sight::Smoke, .. } => format!("smoke rising over the {}", place(p)),
            Observation::PersonSeen { who: w, place: p, minutes, at_scene, .. } => {
                let when = match minutes {
                    m if m < -2 => format!("{} minutes before the fire", -m),
                    m if m > 2 => format!("{m} minutes after the fire broke out"),
                    _ => "when the fire broke out".to_string(),
                };
                let _ = at_scene;
                format!("{} at the {} {when}", who(w), place(p))
            }
            Observation::ActSeen { who: w, deliberate: true, .. } => format!("{} setting the fire on purpose", who(w)),
            Observation::ActSeen { who: w, deliberate: false, .. } => format!("{} starting the fire by accident", who(w)),
            Observation::OwnAct { deliberate: true, .. } => "setting the fire yourself".into(),
            Observation::OwnAct { deliberate: false, .. } => "knocking the lantern over yourself: the fire was your accident".into(),
            Observation::Found { trace: Trace::SmashedLantern { owner }, place: p, .. } => format!("the {}'s own lantern smashed among the sacks, oil spilled ({}'s lantern)", place(p), who(owner)),
            Observation::Found { trace: Trace::MarkedFlask { mark }, place: p, .. } => format!("an oil flask stamped with {}'s mark by the scorched wall of the {}", who(mark), place(p)),
            Observation::Found { trace: Trace::Ashes, place: p, .. } => format!("scorched sacks and ash in the {}", place(p)),
            Observation::Asserts { prop, stance } => format!("{}{}", if stance { "" } else { "it is not so that " }, self.prop_text(viewer, &prop)),
        }
    }

    pub fn prop_text(&self, viewer: AgentId, p: &Prop) -> String {
        let who = |a: AgentId| self.called(viewer, a);
        let group = |g: GroupId| self.groups.get(&g).map_or("them".to_string(), |g| format!("the people of {}", g.name));
        match *p {
            Prop::FireOccurred { .. } => "the granary burned".into(),
            Prop::Present { who: w, .. } => format!("{} was at the granary when it caught", who(w)),
            Prop::Caused { who: w, .. } => format!("{} started the granary fire", who(w)),
            Prop::Deliberate { .. } => "the fire was set on purpose".into(),
            Prop::BelongsTo { who: w, group: g } => format!("{} belongs to {}", who(w), group(g)),
            Prop::TestimonyFalse { claim } => {
                let c = &self.claims[&claim];
                format!("{} lied in saying they saw {}", who(c.issuer), self.describe(viewer, &c.content))
            }
            Prop::GroupDangerous { group: g } => format!("{} are dangerous", group(g)),
            Prop::EscortInForce => "visiting traders must be escorted near the granary".into(),
        }
    }

    /// How a held item reads to its holder ("Hilde says she saw ...").
    pub fn item_text(&self, viewer: AgentId, item: Item) -> String {
        match item {
            Item::Evidence(e) => {
                let ev = &self.evidence[&e];
                match ev.kind {
                    EvidenceKind::Physical => format!("Found: {}", self.describe(viewer, &ev.content)),
                    // One's own act is done, not seen.
                    EvidenceKind::Observation => match ev.content {
                        Observation::OwnAct { deliberate: true, .. } => "You set the fire yourself".into(),
                        Observation::OwnAct { deliberate: false, .. } => "You knocked the lantern over yourself: the fire was your accident".into(),
                        _ => format!("You saw {}", self.describe(viewer, &ev.content)),
                    },
                }
            }
            Item::Claim(c) => {
                let cl = &self.claims[&c];
                let by = self.called(viewer, cl.issuer);
                let speaker = if cl.institution.is_some() { format!("{by} (for the town)") } else { by };
                match cl.content {
                    // A confession, retold by someone else (or read back).
                    Observation::OwnAct { deliberate: true, .. } if cl.issuer != viewer => format!("{speaker} says they set the fire themselves"),
                    Observation::OwnAct { deliberate: false, .. } if cl.issuer != viewer => format!("{speaker} says they knocked the lantern over: the fire was their accident"),
                    Observation::Found { .. } => format!("{speaker} says they found {}", self.describe(viewer, &cl.content)),
                    Observation::Asserts { .. } => format!("{speaker} says {}", self.describe(viewer, &cl.content)),
                    _ => format!("{speaker} says they saw {}", self.describe(viewer, &cl.content)),
                }
            }
        }
    }

    /// What `speaker` says aloud when sharing an item with `listener`
    /// (naming people the way the speaker knows them).
    fn speech_for(&self, speaker: AgentId, listener: AgentId, item: Item) -> String {
        let d = |c: &Observation| self.describe(speaker, c).replace("you ", "me ");
        let _ = listener;
        match item {
            Item::Evidence(e) => {
                let ev = &self.evidence[&e];
                match ev.kind {
                    EvidenceKind::Physical => format!("Look what I found: {}.", d(&ev.content)),
                    EvidenceKind::Observation => format!("I saw {}.", d(&ev.content)),
                }
            }
            Item::Claim(c) => {
                let cl = &self.claims[&c];
                if let Some(w) = &cl.words
                    && cl.issuer == speaker
                {
                    return w.clone();
                }
                if let (Observation::OwnAct { deliberate, .. }, true) = (cl.content, cl.issuer == speaker) {
                    return if deliberate { "It was me. I set the fire.".into() } else { "It was me... I knocked the lantern over. The fire was my doing, an accident.".into() };
                }
                let content = d(&cl.content);
                if cl.issuer == speaker {
                    match cl.content {
                        Observation::Found { .. } => format!("I found {content}."),
                        Observation::Asserts { .. } => format!("I tell you, {content}."),
                        _ => format!("I saw {content}."),
                    }
                } else if let Observation::OwnAct { deliberate, .. } = cl.content {
                    let who = self.called(speaker, cl.issuer);
                    if deliberate { format!("{who} says they set the fire themselves.") } else { format!("{who} says they knocked the lantern over, and the fire was their accident.") }
                } else {
                    format!("{} says they saw {content}.", self.called(speaker, cl.issuer))
                }
            }
        }
    }

    // ── Sharing ─────────────────────────────────────────────────────────

    /// The main proposition an item bears on for its holder, and which way.
    fn main_prop(&self, holder: AgentId, item: Item) -> Option<(Prop, i8)> {
        let h = self.held.get(&holder)?.iter().find(|h| h.item == item)?;
        h.base.iter().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|(p, v, _)| (*p, if *v >= 0.0 { 1 } else { -1 }))
    }

    /// Share an item: a speaker's own observation becomes their testimony;
    /// a claim heard from someone is relayed as theirs (same root). The
    /// player shows physical evidence they carry.
    pub(crate) fn share(&mut self, speaker: AgentId, listener: AgentId, item: Item, channel: Channel) -> Option<ExposureId> {
        let deliver = match item {
            Item::Evidence(e) if channel == Channel::Player && self.evidence[&e].kind == EvidenceKind::Physical => Item::Evidence(e),
            Item::Evidence(e) => Item::Claim(self.testimony_for(speaker, e)),
            Item::Claim(c) => Item::Claim(c),
        };
        let mut text = self.speech_for(speaker, listener, deliver);
        // Hearing someone named, the listener learns the name.
        let named = match deliver {
            Item::Evidence(e) => self.evidence[&e].content.people(),
            Item::Claim(c) => {
                let mut v = self.claims[&c].content.people();
                v.push(self.claims[&c].issuer);
                v
            }
        };
        for who in named {
            if who != listener && self.knows(speaker, who) {
                self.names_heard.insert((listener, who));
            }
        }
        let place = self.agents[&speaker].node;
        let e = self.event(EventKind::Conversation, vec![speaker, listener], Some(place), "shared what they know", None, None);
        // Reasoned replies bring their own words; the template stays silent.
        if !std::mem::take(&mut self.quiet_share) {
            self.say(speaker, vec![listener], text.clone(), None);
            self.converse(speaker, listener, std::mem::take(&mut text));
        }
        let x = self.expose(listener, deliver, channel, Some(speaker), None);
        if let Some((prop, support)) = self.main_prop(speaker, item).or_else(|| self.main_prop(listener, deliver)) {
            self.public(speaker, prop, support, Audience::Person(listener), vec![listener], e);
        }
        if let Some(x) = x {
            let s = format!("{} told me: {}", self.called(listener, speaker), self.item_text(listener, deliver));
            self.episode(listener, Topic::Fire, vec![speaker], vec![e], vec![x], s, 0.6);
        }
        self.effect(listener, speaker, Effect::Talked, Cause::Event(e));
        self.effect(speaker, listener, Effect::Talked, Cause::Event(e));
        x
    }

    /// Record a public position (what was said to whom).
    pub(crate) fn public(&mut self, speaker: AgentId, prop: Prop, support: i8, audience: Audience, heard_by: Vec<AgentId>, event: EventId) {
        let p = PublicPosition { speaker, prop, support, audience, heard_by, at: self.now, event };
        self.publics.push(p.clone());
        self.push(Change::Public(p));
        let groups = self.groups_of(speaker);
        self.summaries.on_public(speaker, &groups, prop, support);
    }

    /// What a person would bring up, most salient first. They keep quiet
    /// about what incriminates them (unless candid), and don't repeat what
    /// they believe false.
    pub fn shareable(&self, a: AgentId) -> Vec<(f32, Item)> {
        let me = &self.agents[&a];
        let mut out: Vec<(f32, Item)> = Vec::new();
        for h in self.held.get(&a).into_iter().flatten() {
            if h.claim.is_some_and(|c| self.confidence(a, &Prop::TestimonyFalse { claim: c }).is_some_and(|v| v >= 0.6)) {
                continue;
            }
            let content = match h.item {
                Item::Evidence(e) => self.evidence[&e].content,
                Item::Claim(c) => self.claims[&c].content,
            };
            let incriminating = match content {
                Observation::OwnAct { .. } => true,
                Observation::PersonSeen { who, at_scene: true, .. } => who == a,
                Observation::Found { trace: Trace::SmashedLantern { owner }, .. } => owner == a,
                _ => false,
            };
            if incriminating && me.disposition.candor < 0.85 {
                continue;
            }
            let weight = match content {
                Observation::ActSeen { .. } => 1.0,
                Observation::Found { trace: Trace::Ashes, .. } => 0.4,
                Observation::Found { .. } => 0.9,
                Observation::PersonSeen { at_scene: true, .. } => 0.8,
                Observation::PersonSeen { .. } => 0.55,
                Observation::FireSeen { .. } => 0.6,
                Observation::OwnAct { .. } => 0.9,
                Observation::Asserts { .. } => 0.5,
            };
            let age_h = self.now.since(self.exposures[&h.exposure].at) as f32 / HOUR as f32;
            out.push((weight / (1.0 + age_h / 8.0), h.item));
        }
        // Claims they issued themselves (a liar keeps telling theirs).
        for c in self.claims.values().filter(|c| c.issuer == a && c.cites.is_none() && c.institution.is_none()) {
            let age_h = self.now.since(c.at) as f32 / HOUR as f32;
            out.push((1.2 / (1.0 + age_h / 12.0), Item::Claim(c.id)));
        }
        out.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        out
    }

    /// A routine contact: one nearby known person, one salient item.
    pub(crate) fn contact(&mut self, a: AgentId) {
        let Some(me) = self.agents.get(&a).cloned() else { return };
        if !me.alive() || me.kind == AgentKind::Player {
            return;
        }
        let gap = self.config.contact_interval + self.streams.contact.below(20) as i64 * MINUTE;
        self.schedule(self.now.plus(gap), Due::Contact(a));
        if me.away || me.travel.is_some() || me.intent.activity == Activity::Rest {
            return;
        }
        self.metrics.contacts += 1;
        let r = self.config.contact_radius;
        let mut near: Vec<(f32, AgentId)> = self
            .nearby(me.pos, r)
            .into_iter()
            .filter(|b| *b != a && Some(*b) != self.player)
            .filter(|b| {
                let x = &self.agents[b];
                x.active() && x.travel.is_none() && x.intent.activity != Activity::Rest && dist(x.pos, me.pos) <= r && self.knows(a, *b)
            })
            .map(|b| {
                let e = self.edge(a, b);
                (e.familiarity + e.affection, b)
            })
            .collect();
        if near.is_empty() {
            return;
        }
        near.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let pick = self.streams.contact.below(near.len().min(3));
        let b = near[pick].1;
        // An exchange of news: the one who starts it shares something new
        // to the other if they can; otherwise the other does.
        let news_for = |from: AgentId, to: AgentId| {
            self.shareable(from).into_iter().map(|(_, i)| i).find(|i| {
                let deliver = match *i {
                    Item::Evidence(e) => self.testimony.get(&(from, e)).map(|c| Item::Claim(*c)),
                    c => Some(c),
                };
                deliver.is_none_or(|d| !self.delivered.contains(&(to, d, Some(from))) && !self.holds(to, d))
            })
        };
        let exchange = news_for(a, b).map(|i| (a, b, i)).or_else(|| news_for(b, a).map(|i| (b, a, i)));
        match exchange {
            Some((from, to, item)) => {
                self.share(from, to, item, Channel::Conversation);
            }
            None => {
                let place = me.node;
                let e = self.event(EventKind::Conversation, vec![a, b], Some(place), "passed the time", None, None);
                self.say(a, vec![b], "Fair day.".into(), None);
                self.effect(b, a, Effect::Talked, Cause::Event(e));
                self.effect(a, b, Effect::Talked, Cause::Event(e));
            }
        }
        let a2 = self.agents.get_mut(&a).unwrap();
        a2.last_contact = Some(self.now);
    }

    /// People within `r` of `p` (spatial buckets; exact distance checked by callers).
    pub fn nearby(&self, p: [f32; 2], r: f32) -> Vec<AgentId> {
        if self.buckets.cell > 0.0 {
            self.buckets.near(p, r)
        } else {
            Buckets::build(16.0, self.agents.values()).near(p, r)
        }
    }

    /// `witness` answers `asker`'s question about the fire from what they
    /// hold, as far as their candor and trust in the asker allow.
    pub(crate) fn testify(&mut self, witness: AgentId, asker: AgentId) {
        // The player's words and knowledge are theirs to give.
        if Some(witness) == self.player {
            return;
        }
        let me = self.agents[&witness].clone();
        let trust = self.edge(witness, asker);
        let open = me.disposition.candor * (0.6 + 0.4 * trust.honesty) + 0.2 * trust.affection;
        let items: Vec<Item> = self
            .shareable(witness)
            .into_iter()
            .map(|(_, i)| i)
            .filter(|i| matches!(i, Item::Evidence(e) if self.evidence[e].kind == EvidenceKind::Observation || self.evidence[e].kind == EvidenceKind::Physical) || matches!(i, Item::Claim(c) if self.claims[c].issuer == witness))
            .take(if open >= 0.45 { 3 } else { 1 })
            .collect();
        if items.is_empty() || open < 0.25 {
            let text = if open < 0.25 { "I've nothing to say to you." } else { "I didn't see anything that would help." };
            self.say(witness, vec![asker], text.into(), None);
            self.converse(witness, asker, text.into());
            return;
        }
        for item in items {
            self.share(witness, asker, item, Channel::Conversation);
        }
    }

    /// Search the place one is at.
    pub(crate) fn investigate(&mut self, a: AgentId) {
        let me = self.agents[&a].clone();
        self.receipts.insert(format!("investigated:{a}:{}", self.now.day()));
        let found: Vec<EvidenceId> = self
            .evidence
            .values()
            .filter(|e| matches!(e.visibility, Visibility::OnSite { place, from } if from <= self.now && (place == me.node || dist(self.graph.pos(place), me.pos) <= self.graph.locations[&place].radius + 2.0)))
            .map(|e| e.id)
            .collect();
        let e = self.event(EventKind::Investigation, vec![a], Some(me.node), &format!("searched; found {}", found.len()), None, None);
        let mut xs = Vec::new();
        for f in found {
            if let Some(x) = self.expose(a, Item::Evidence(f), Channel::Investigation, None, None) {
                xs.push(x);
            }
        }
        if !xs.is_empty() {
            let s = format!("Searched the {} and found {} things.", self.graph.name(me.node), xs.len());
            self.episode(a, Topic::Fire, vec![], vec![e], xs, s, 0.8);
        }
    }
}
