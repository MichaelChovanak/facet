//! The social reducer: `apply(input) -> changes`, in order, deterministic.
//!
//! [`Sim`] is the whole social state, independent of Bevy, rendering,
//! SQLite and any network client, so it runs the same in the game, in tests
//! and in the headless benchmark. Every mutation gets the next stable
//! sequence number; follow-up work from one input (belief cascades) runs
//! from a bounded queue with explicit causes instead of recursing into
//! unrelated people.
//!
//! The hidden truth of the scenario lives in a private field ([`Truth`]);
//! only the developer truth view reads it (`privileged_truth`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::beliefs::*;
use super::economy::*;
use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::relationships::*;
use super::scenario::*;
use super::world::*;

/// Who moves bodies along routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Movement {
    /// The reducer steps positions itself (headless, tests).
    Simulated,
    /// Engine creatures walk; the plugin reports arrivals and blockages.
    Physical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    /// Simulated milliseconds per social step.
    pub step: i64,
    /// Real seconds per simulated day (20 minutes: 72 sim s per real s).
    pub day_seconds: f32,
    pub movement: Movement,
    /// m/s along routes (simulated movement).
    pub walk_speed: f32,
    /// Each resident starts at most one contact per this long.
    pub contact_interval: i64,
    /// Contacts started per step, at most.
    pub contacts_per_step: usize,
    /// Scheduled transitions processed per step, at most (the rest wait,
    /// counted as lag, never skipped).
    pub due_per_step: usize,
    /// Follow-up work units per input, at most (the rest carry over).
    pub followups_per_input: usize,
    /// Perception radii (m): flames, smoke, people at the scene.
    pub flames_radius: f32,
    pub smoke_radius: f32,
    pub scene_radius: f32,
    pub act_radius: f32,
    pub hazard_radius: f32,
    pub hazard_minutes: i64,
    /// Contacts reach this far (m).
    pub contact_radius: f32,
    pub beliefs: BeliefConfig,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            step: 10 * SECOND,
            day_seconds: 1200.0,
            movement: Movement::Simulated,
            walk_speed: 1.4,
            contact_interval: HOUR,
            contacts_per_step: 6,
            due_per_step: 64,
            followups_per_input: 48,
            flames_radius: 18.0,
            smoke_radius: 70.0,
            scene_radius: 14.0,
            act_radius: 10.0,
            hazard_radius: 7.0,
            hazard_minutes: 120,
            contact_radius: 7.0,
            beliefs: BeliefConfig::default(),
        }
    }
}

impl SimConfig {
    /// Simulated seconds per real second.
    pub fn rate(&self) -> f32 {
        DAY as f32 / 1000.0 / self.day_seconds
    }
}

/// A scheduled transition, processed in (time, sequence) order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Due {
    /// The end of the current plan (stale if the plan changed since).
    Reconsider(AgentId),
    /// Look again now (an errand starts, danger, a return).
    Wake(AgentId),
    Contact(AgentId),
    Fire,
    Alarm { fire: EventId, by: AgentId },
    /// The next chunk of observers perceives the fire (from the snapshot).
    Perceive { from: usize },
    Messenger { claim: ClaimId, by: AgentId, home: LocationId, event: EventId },
    Accusation { fire: EventId },
    Rations,
    Council,
    /// The meeting's fallback: if no reasoning proposed anything, the rule decides.
    CouncilFallback { since: SimTime },
    CloseBallot(BallotId),
    Deadline(CommitmentId),
    OfferCheck(OfferId),
    Leave(AgentId),
    Return(AgentId),
    Depart(AgentId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hazard {
    pub place: LocationId,
    pub center: [f32; 2],
    pub radius: f32,
    pub until: SimTime,
    pub event: EventId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub speaker: AgentId,
    pub text: String,
    pub at: SimTime,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub turns: Vec<Turn>,
}

/// The privileged scenario truth. Private to this module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Truth {
    pub fixture: String,
    pub cause: Option<AgentId>,
    pub deliberate: bool,
    pub liar: Option<AgentId>,
    pub accused: Option<AgentId>,
    pub false_claim: Option<ClaimId>,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FireState {
    pub spec: Option<FireSpec>,
    pub event: Option<EventId>,
    pub place: Option<LocationId>,
    pub grain_lost: i64,
    /// Who stood where when it broke out, perceived a chunk at a time.
    pub snapshot: Option<FireSnapshot>,
}

/// Positions at the moment of the fire. (The privileged actor is kept
/// here only to decide who could see the act; it never reaches a context.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FireSnapshot {
    pub fire: EventId,
    pub place: LocationId,
    pub center: [f32; 2],
    pub at: SimTime,
    /// Everyone present, sorted by ID: (who, where, a guard?).
    pub people: Vec<(AgentId, [f32; 2], bool)>,
    /// Those at the scene, nearest the fire first.
    pub at_scene: Vec<AgentId>,
    pub actor: Option<(AgentId, [f32; 2])>,
    pub deliberate: bool,
    /// Who had left the scene in the last half hour, and when.
    pub earlier: Vec<(AgentId, SimTime)>,
    /// When each person at the scene got there (to know who saw the earlier ones).
    pub here_since: Vec<(AgentId, SimTime)>,
}

/// An escort under way: guard with trader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Escort {
    pub guard: AgentId,
    pub trader: AgentId,
    pub since: SimTime,
}

/// Work done and lag, for telemetry. Not part of social state.
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub inputs: u64,
    pub ticks: u64,
    pub due_processed: u64,
    /// Due transitions left waiting at the end of the last step.
    pub due_backlog: usize,
    /// How far behind the oldest waiting transition is (sim ms).
    pub due_lag: i64,
    pub contacts: u64,
    pub contacts_deferred: u64,
    pub exposures: u64,
    pub revisions: u64,
    pub followups: u64,
    pub followups_deferred: u64,
    pub rejected: u64,
    pub path_failures: u64,
    /// Units of work that overran the 2 ms slice: (sim time, what, ms).
    pub slow_units: Vec<(SimTime, String, f32)>,
    /// The slowest step so far: (sim time, total ms, breakdown).
    pub slowest_step: (SimTime, f32, String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub seq: Seq,
    pub changes: Vec<Change>,
    pub rejected: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Followup {
    Recompute { agent: AgentId, props: Vec<Prop>, reason: RevisionReason },
    /// The agent's trust in `of` changed: recompute what came through them.
    Trust { agent: AgentId, of: AgentId },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sim {
    pub config: SimConfig,
    pub scenario: String,
    pub seed: u64,
    pub ids: IdAlloc,
    pub now: SimTime,
    pub tick: u64,
    pub streams: Streams,
    pub graph: Graph,
    pub agents: BTreeMap<AgentId, Agent>,
    pub player: Option<AgentId>,
    pub groups: BTreeMap<GroupId, Group>,
    pub town: Option<GroupId>,
    pub council: Option<GroupId>,
    pub journal: Vec<WorldEvent>,
    pub evidence: BTreeMap<EvidenceId, EvidenceRecord>,
    pub claims: BTreeMap<ClaimId, Claim>,
    pub exposures: BTreeMap<ExposureId, Exposure>,
    /// Each person's holdings, indexed for belief evaluation.
    pub held: BTreeMap<AgentId, Vec<Held>>,
    /// Delivery dedup: (recipient, item, speaker).
    pub delivered: BTreeSet<(AgentId, Item, Option<AgentId>)>,
    /// Names learned by hearing someone named: (listener, named).
    pub names_heard: BTreeSet<(AgentId, AgentId)>,
    /// The testimony claim each person issued for each piece of their own
    /// evidence (so retelling one's own observation is one claim).
    #[serde(with = "crate::settlement::ids::pairs")]
    pub testimony: BTreeMap<(AgentId, EvidenceId), ClaimId>,
    #[serde(with = "crate::settlement::ids::nested_pairs")]
    pub beliefs: BTreeMap<AgentId, BTreeMap<Prop, BeliefState>>,
    pub revisions: Vec<BeliefRevision>,
    pub rels: Relationships,
    pub publics: Vec<PublicPosition>,
    pub summaries: Summaries,
    pub ballots: BTreeMap<BallotId, Ballot>,
    pub policies: BTreeMap<PolicyId, Policy>,
    pub ledger: Ledger,
    pub offers: BTreeMap<OfferId, Offer>,
    pub commitments: BTreeMap<CommitmentId, Commitment>,
    pub trade: TradeStats,
    pub escorts: Vec<Escort>,
    pub episodes: BTreeMap<AgentId, Vec<Episode>>,
    /// Reasoning requested and not yet resolved.
    pub jobs: BTreeMap<JobId, JobRequest>,
    pub jobs_done: BTreeSet<JobId>,
    #[serde(with = "crate::settlement::ids::pairs")]
    pub conversations: BTreeMap<(AgentId, AgentId), Conversation>,
    #[serde(with = "crate::settlement::ids::pairs")]
    pub due: BTreeMap<(SimTime, u64), Due>,
    pub due_n: u64,
    pub hazards: Vec<Hazard>,
    pub fire: FireState,
    /// Idempotency keys of applied action receipts.
    pub receipts: BTreeSet<String>,
    /// Dependency versions ("stock:a3", "conv:a1:a29", "ballot:b1", ...).
    pub versions: BTreeMap<String, u64>,
    /// Scripted routine stretches: agent -> (place, from, until, note).
    pub errands: BTreeMap<AgentId, Vec<(LocationId, SimTime, SimTime, String)>>,
    pub followups: VecDeque<Followup>,
    pub council_hour: i64,
    /// When each person last got a reflection job.
    pub last_reflection: BTreeMap<AgentId, SimTime>,
    /// People who moved (simulated movement steps them).
    pub moving: BTreeSet<AgentId>,
    /// Persistent IDs of the spec's places and people, by spec index.
    pub places: Vec<LocationId>,
    pub roster: Vec<AgentId>,
    /// Current group memberships per person (an index over `groups`).
    #[serde(default)]
    pub member_of: BTreeMap<AgentId, Vec<GroupId>>,
    /// The visitors (a short list: market lookups don't scan everyone).
    #[serde(default)]
    pub visitors: Vec<AgentId>,
    /// Talks with the player not yet remembered: the other person and the
    /// index of the talk's first turn in their conversation.
    #[serde(default)]
    pub talks: BTreeMap<AgentId, usize>,
    /// Each person's day so far: (started, place, activity), today only
    /// (what they can say of their own day).
    #[serde(default)]
    pub day_log: BTreeMap<AgentId, Vec<(SimTime, LocationId, Activity)>>,
    /// Recent arrivals at each place: (who, arrived, left).
    pub visits: BTreeMap<LocationId, Vec<(AgentId, SimTime, Option<SimTime>)>>,
    truth: Truth,
    #[serde(skip)]
    pub metrics: Metrics,
    /// Spatial buckets, rebuilt each step.
    #[serde(skip)]
    pub buckets: Buckets,
    #[serde(skip)]
    changes: Vec<Change>,
    /// The next share speaks no template words (a reasoned reply's own
    /// speech says it).
    #[serde(skip)]
    pub(crate) quiet_share: bool,
}

/// A person's trust, read from their own relationship records.
pub struct TrustOf<'a> {
    pub sim: &'a Sim,
    pub holder: AgentId,
}

impl TrustView for TrustOf<'_> {
    fn honesty(&self, of: AgentId) -> f32 {
        if of == self.holder { 1.0 } else { self.sim.edge(self.holder, of).honesty }
    }
    fn competence(&self, of: AgentId) -> f32 {
        if of == self.holder { 1.0 } else { self.sim.edge(self.holder, of).competence }
    }
    fn affection(&self, of: AgentId) -> f32 {
        if of == self.holder { 1.0 } else { self.sim.edge(self.holder, of).affection }
    }
}

impl PeopleView for Sim {
    fn outsider(&self, holder: AgentId, who: AgentId) -> bool {
        let kind = |a: AgentId| self.agents.get(&a).map(|a| a.kind);
        match (kind(holder), kind(who)) {
            (Some(AgentKind::Resident), Some(k)) => k != AgentKind::Resident,
            (Some(AgentKind::Visitor), Some(k)) => k != AgentKind::Visitor,
            (Some(AgentKind::Player), Some(k)) => k != AgentKind::Player,
            _ => true,
        }
    }
}

/// Belief thresholds for level effects (with hysteresis).
pub const SUSPECT_ON: f32 = 0.6;
pub const SUSPECT_OFF: f32 = 0.45;
pub const LIE_ON: f32 = 0.7;
pub const LIE_OFF: f32 = 0.5;

impl Sim {
    // ── Construction ────────────────────────────────────────────────────

    pub fn new(spec: &ScenarioSpec, config: SimConfig) -> Self {
        let mut s = Sim {
            config,
            scenario: spec.name.clone(),
            seed: spec.seed,
            ids: IdAlloc::default(),
            now: spec.start,
            tick: 0,
            streams: Streams::new(spec.seed),
            graph: Graph::default(),
            agents: BTreeMap::new(),
            player: None,
            groups: BTreeMap::new(),
            town: None,
            council: None,
            journal: Vec::new(),
            evidence: BTreeMap::new(),
            claims: BTreeMap::new(),
            exposures: BTreeMap::new(),
            held: BTreeMap::new(),
            delivered: BTreeSet::new(),
            names_heard: BTreeSet::new(),
            testimony: BTreeMap::new(),
            beliefs: BTreeMap::new(),
            revisions: Vec::new(),
            rels: Relationships::default(),
            publics: Vec::new(),
            summaries: Summaries::default(),
            ballots: BTreeMap::new(),
            policies: BTreeMap::new(),
            ledger: Ledger::default(),
            offers: BTreeMap::new(),
            commitments: BTreeMap::new(),
            trade: TradeStats::default(),
            escorts: Vec::new(),
            episodes: BTreeMap::new(),
            jobs: BTreeMap::new(),
            jobs_done: BTreeSet::new(),
            conversations: BTreeMap::new(),
            due: BTreeMap::new(),
            due_n: 0,
            hazards: Vec::new(),
            fire: FireState { spec: spec.fire.clone(), event: None, place: None, grain_lost: 0, snapshot: None },
            receipts: BTreeSet::new(),
            versions: BTreeMap::new(),
            errands: BTreeMap::new(),
            followups: VecDeque::new(),
            council_hour: spec.council_hour,
            last_reflection: BTreeMap::new(),
            moving: BTreeSet::new(),
            visits: BTreeMap::new(),
            places: Vec::new(),
            roster: Vec::new(),
            visitors: Vec::new(),
            member_of: BTreeMap::new(),
            day_log: BTreeMap::new(),
            talks: BTreeMap::new(),
            truth: Truth { fixture: String::new(), cause: None, deliberate: false, liar: None, accused: None, false_claim: None, note: String::new() },
            metrics: Metrics::default(),
            buckets: Buckets::default(),
            changes: Vec::new(),
            quiet_share: false,
        };
        let locs: Vec<LocationId> = spec
            .locations
            .iter()
            .map(|l| {
                let id = s.ids.location();
                s.graph.add(Location { id, name: l.name.clone(), kind: l.kind, pos: l.pos, radius: l.radius });
                id
            })
            .collect();
        for &(a, b) in &spec.edges {
            s.graph.connect(locs[a], locs[b]);
        }
        let groups: Vec<GroupId> = spec
            .groups
            .iter()
            .map(|g| {
                let id = s.ids.group();
                s.groups.insert(id, Group { id, name: g.name.clone(), kind: g.kind, members: vec![], officials: vec![], feed: vec![] });
                if g.kind == GroupKind::Town && s.town.is_none() {
                    s.town = Some(id);
                }
                if g.kind == GroupKind::Council && s.council.is_none() {
                    s.council = Some(id);
                }
                id
            })
            .collect();
        let start = spec.start;
        let agents: Vec<AgentId> = spec
            .agents
            .iter()
            .map(|a| {
                let id = s.ids.agent();
                let home = locs[a.home];
                let pos = s.graph.pos(home);
                let intent = Intent { activity: Activity::Idle, place: home, since: start, until: start, scores: vec![], note: String::new() };
                s.agents.insert(
                    id,
                    Agent {
                        id,
                        name: a.name.clone(),
                        kind: a.kind,
                        descriptor: a.descriptor.clone(),
                        household: a.household.map(|h| groups[h]),
                        home,
                        work: locs[a.work],
                        roles: a.roles.clone(),
                        disposition: a.disposition,
                        life: Life::Alive,
                        needs: Needs { hunger: 0.2, fatigue: 0.1, social: 0.3 },
                        node: home,
                        pos,
                        travel: None,
                        intent,
                        last_contact: None,
                        away: false,
                    },
                );
                if a.kind == AgentKind::Player {
                    s.player = Some(id);
                }
                for &g in &a.groups {
                    s.groups.get_mut(&groups[g]).unwrap().members.push(Membership { agent: id, from: start, until: None });
                    s.member_of.entry(id).or_default().push(groups[g]);
                }
                for &g in &a.official_of {
                    s.groups.get_mut(&groups[g]).unwrap().officials.push(id);
                }
                id
            })
            .collect();
        s.places = locs.clone();
        s.roster = agents.clone();
        s.visitors = s.agents.values().filter(|a| a.kind == AgentKind::Visitor).map(|a| a.id).collect();
        for r in &spec.relationships {
            let (from, to) = (agents[r.from], agents[r.to]);
            s.rels.seed(Relationship {
                subject: from,
                target: Target::Agent(to),
                honesty: r.honesty,
                competence: r.competence,
                affection: r.affection,
                fear: 0.0,
                familiarity: r.familiarity,
                support: vec![],
                updated: start,
            });
        }
        let legs: Vec<Leg> = spec
            .stock
            .iter()
            .map(|(o, g, q)| {
                let to = match *o {
                    OwnerSpec::Agent(i) => Owner::Agent(agents[i]),
                    OwnerSpec::Group(i) => Owner::Group(groups[i]),
                };
                Leg { from: Owner::World, to, good: *g, qty: *q }
            })
            .collect();
        if !legs.is_empty() {
            let (id, seq) = (s.ids.tx(), s.ids.seq());
            let _ = s.ledger.commit(id, TxKind::Stock, legs, "initial-stock".into(), vec![], start, seq);
        }
        for e in &spec.errands {
            s.errands.entry(agents[e.agent]).or_default().push((locs[e.place], e.from, e.until, e.note.clone()));
            // A scripted stretch starts on time, whatever else was planned.
            s.schedule(e.from, Due::Wake(agents[e.agent]));
        }
        for t in &spec.trips {
            s.schedule(t.leave, Due::Leave(agents[t.agent]));
            s.schedule(t.back, Due::Return(agents[t.agent]));
        }
        if let Some(f) = &spec.fire {
            s.schedule(f.at, Due::Fire);
            let a = |i: usize| agents[i];
            s.truth = match f.fixture {
                Fixture::Accident { actor } => Truth { fixture: "accident".into(), cause: Some(a(actor)), deliberate: false, liar: None, accused: None, false_claim: None, note: "a handling accident".into() },
                Fixture::Arson { arsonist } => Truth { fixture: "arson".into(), cause: Some(a(arsonist)), deliberate: true, liar: None, accused: None, false_claim: None, note: "set deliberately by a visiting trader".into() },
                Fixture::FalseAccusation { actor, liar, accused, .. } => {
                    Truth { fixture: "false-accusation".into(), cause: Some(a(actor)), deliberate: false, liar: Some(a(liar)), accused: Some(a(accused)), false_claim: None, note: "an accident, then a knowingly false accusation".into() }
                }
            };
        }
        // Spawn records, daily schedules, everyone's first decision.
        let ids: Vec<AgentId> = s.agents.keys().copied().collect();
        for id in &ids {
            let place = s.agents[id].node;
            s.event(EventKind::Spawned, vec![*id], Some(place), "spawned", None, None);
        }
        let mut t = SimTime::at(start.day(), 7, 0);
        if t < start {
            t = t.plus(DAY);
        }
        s.schedule(t, Due::Rations);
        let mut c = SimTime::at(start.day(), spec.council_hour, 0);
        if c < start {
            c = c.plus(DAY);
        }
        s.schedule(c, Due::Council);
        for (i, id) in ids.iter().enumerate() {
            if s.agents[id].kind == AgentKind::Player {
                continue;
            }
            s.schedule(start.plus(i as i64 * SECOND), Due::Wake(*id));
            let first = s.streams.contact.below(60) as i64;
            s.schedule(start.plus(first * MINUTE), Due::Contact(*id));
        }
        s.changes.clear();
        s
    }

    /// The hidden truth. For the developer truth view only: never for
    /// contexts, templates or mock decisions.
    pub fn privileged_truth(&self) -> &Truth {
        &self.truth
    }

    pub(crate) fn set_false_claim(&mut self, c: ClaimId) {
        self.truth.false_claim = Some(c);
    }

    // ── Small helpers ───────────────────────────────────────────────────

    pub fn schedule(&mut self, at: SimTime, due: Due) {
        self.due_n += 1;
        self.due.insert((at, self.due_n), due);
    }

    pub fn bump_version(&mut self, key: String) {
        *self.versions.entry(key).or_insert(0) += 1;
    }

    pub fn version(&self, key: &str) -> u64 {
        self.versions.get(key).copied().unwrap_or(0)
    }

    pub fn agent(&self, id: AgentId) -> &Agent {
        &self.agents[&id]
    }

    pub fn name(&self, id: AgentId) -> &str {
        self.agents.get(&id).map_or("someone", |a| a.name.as_str())
    }

    /// The relationship as `subject` holds it (defaults if none recorded).
    pub fn edge(&self, subject: AgentId, of: AgentId) -> Relationship {
        self.rels.get(subject, Target::Agent(of)).cloned().unwrap_or_else(|| self.fresh_edge(subject, of))
    }

    pub fn fresh_edge(&self, subject: AgentId, of: AgentId) -> Relationship {
        let d = self.agents.get(&subject).map(|a| a.disposition).unwrap_or_default();
        default_edge(subject, Target::Agent(of), &d, self.outsider(subject, of))
    }

    /// Does `viewer` know `who` by name?
    pub fn knows(&self, viewer: AgentId, who: AgentId) -> bool {
        if viewer == who {
            return true;
        }
        let (Some(v), Some(w)) = (self.agents.get(&viewer), self.agents.get(&who)) else { return false };
        (v.kind == AgentKind::Resident && w.kind == AgentKind::Resident)
            || (v.kind == AgentKind::Visitor && w.kind == AgentKind::Visitor)
            || self.names_heard.contains(&(viewer, who))
            || self.rels.get(viewer, Target::Agent(who)).is_some_and(|r| r.familiarity >= 0.15)
    }

    /// How `viewer` would name `who`. The player has no name in the world
    /// ("You" is the interface's word): others know them by their look,
    /// "the traveller ..." once met.
    pub fn called(&self, viewer: AgentId, who: AgentId) -> String {
        if viewer == who {
            "you".into()
        } else if let Some(p) = self.agents.get(&who).filter(|a| a.kind == AgentKind::Player) {
            match p.descriptor.strip_prefix("a ") {
                Some(rest) if self.knows(viewer, who) => format!("the {rest}"),
                _ => p.descriptor.clone(),
            }
        } else if self.knows(viewer, who) {
            self.name(who).to_string()
        } else {
            self.agents.get(&who).map_or("someone".into(), |a| a.descriptor.clone())
        }
    }

    /// Groups a person currently belongs to.
    pub fn groups_of(&self, a: AgentId) -> Vec<GroupId> {
        match self.member_of.get(&a) {
            Some(gs) => gs.clone(),
            // (A snapshot from before the index existed.)
            None if self.member_of.is_empty() => self.groups.values().filter(|g| g.member_at(a, self.now)).map(|g| g.id).collect(),
            None => vec![],
        }
    }

    pub fn escort_in_force(&self) -> Option<&Policy> {
        self.policies.values().find(|p| p.kind == PolicyKind::EscortTraders && p.in_force(self.now))
    }

    pub fn confidence(&self, a: AgentId, p: &Prop) -> Option<f32> {
        self.beliefs.get(&a).and_then(|b| b.get(p)).map(|b| b.confidence)
    }

    pub fn holds(&self, a: AgentId, item: Item) -> bool {
        self.held.get(&a).is_some_and(|h| h.iter().any(|h| h.item == item))
    }

    pub fn event(&mut self, kind: EventKind, actors: Vec<AgentId>, place: Option<LocationId>, outcome: &str, cause: Option<EventId>, privileged: Option<Privileged>) -> EventId {
        let id = self.ids.event();
        let seq = self.ids.seq();
        let e = WorldEvent { id, seq, at: self.now, kind, actors, place, outcome: outcome.to_string(), cause, schema: SCHEMA_VERSION, privileged };
        self.journal.push(e.clone());
        self.changes.push(Change::Event(e));
        id
    }

    pub(crate) fn push(&mut self, c: Change) {
        self.changes.push(c);
    }

    pub(crate) fn reject(&mut self, actor: AgentId, what: &str, reason: &str, job: Option<JobId>) -> Applied {
        self.metrics.rejected += 1;
        self.changes.push(Change::Rejected { actor, what: what.to_string(), reason: reason.to_string(), job });
        Applied { seq: Seq(self.ids.seq), changes: std::mem::take(&mut self.changes), rejected: Some(reason.to_string()) }
    }

    // ── Applying inputs ─────────────────────────────────────────────────

    /// Apply one input and everything it leads to, in order.
    pub fn apply(&mut self, input: Input) -> Applied {
        self.metrics.inputs += 1;
        let mut rejected = None;
        match input {
            Input::Tick { positions } => self.step(positions),
            Input::Positions(ps) => {
                for (a, p) in ps {
                    if let Some(agent) = self.agents.get_mut(&a) {
                        agent.pos = [p[0] as f32 / 10.0, p[1] as f32 / 10.0];
                    }
                }
            }
            Input::Arrived { agent, node } => self.arrived(agent, node),
            Input::Blocked { agent, from, to } => self.blocked(agent, from, to),
            Input::Attack { attacker, target, damage } => self.attacked(attacker, target, damage),
            Input::Death { agent, pos, by } => self.died(agent, [pos[0] as f32 / 10.0, pos[1] as f32 / 10.0], by),
            Input::Act { actor, action, source, key } => {
                if let Some(k) = &key
                    && !self.receipts.insert(format!("act:{k}"))
                {
                    return self.reject(actor, action.name(), "duplicate receipt", None);
                }
                if let Err(reason) = self.act(actor, action.clone(), source) {
                    let job = if let Source::Reasoning(j) = source { Some(j) } else { None };
                    return self.reject(actor, action.name(), &reason, job);
                }
            }
            Input::Proposal(p) => {
                if let Err(reason) = self.proposal(*p.clone()) {
                    self.jobs.remove(&p.job);
                    self.jobs_done.insert(p.job);
                    return self.reject(p.actor, "proposal", &reason, Some(p.job));
                }
            }
            Input::Dev(Dev::TriggerFire) => {
                if self.fire.event.is_none() && self.fire.spec.is_some() {
                    self.start_fire();
                } else {
                    rejected = Some("the fire has already happened (or there is none)".to_string());
                }
            }
        }
        self.run_followups();
        Applied { seq: Seq(self.ids.seq), changes: std::mem::take(&mut self.changes), rejected }
    }

    fn run_followups(&mut self) {
        let t0 = std::time::Instant::now();
        let mut n = 0;
        while let Some(f) = self.followups.pop_front() {
            if n >= self.config.followups_per_input {
                self.followups.push_front(f);
                self.metrics.followups_deferred += 1;
                break;
            }
            n += 1;
            self.metrics.followups += 1;
            match f {
                Followup::Recompute { agent, props, reason } => self.recompute(agent, props, reason),
                Followup::Trust { agent, of } => {
                    let props = self.props_through(agent, of);
                    self.recompute(agent, props, RevisionReason::Trust(of));
                }
            }
        }
        let ms = t0.elapsed().as_secs_f32() * 1e3;
        if ms > 2.0 && self.metrics.slow_units.len() < 200 {
            self.metrics.slow_units.push((self.now, format!("followups x{n}"), ms));
        }
    }

    /// One social step: advance the clock, integrate movement, run due
    /// transitions in order under the work cap.
    fn step(&mut self, positions: Vec<(AgentId, [i32; 2])>) {
        self.tick += 1;
        self.metrics.ticks += 1;
        let dt = self.config.step;
        self.now = self.now.plus(dt);
        for (a, p) in positions {
            if let Some(agent) = self.agents.get_mut(&a) {
                agent.pos = [p[0] as f32 / 10.0, p[1] as f32 / 10.0];
            }
        }
        let t_step = std::time::Instant::now();
        if self.config.movement == Movement::Simulated {
            self.walk(dt);
        }
        let t_walk = t_step.elapsed().as_secs_f32() * 1e3;
        self.hazards.retain(|h| h.until > self.now);
        if !self.talks.is_empty() {
            self.close_talks();
        }
        // Reasoning nobody answered for four simulated hours is dropped.
        if self.tick.is_multiple_of(360) {
            let old: Vec<JobId> = self.jobs.values().filter(|j| self.now.since(j.created) > 4 * HOUR).map(|j| j.id).collect();
            for j in old {
                self.jobs.remove(&j);
                self.jobs_done.insert(j);
            }
        }
        self.buckets = Buckets::build(16.0, self.agents.values());
        let t_grid = t_step.elapsed().as_secs_f32() * 1e3 - t_walk;
        let mut kinds: BTreeMap<String, (u32, f32)> = BTreeMap::new();
        let mut done = 0;
        let mut contacts = 0;
        let mut skipped: Vec<((SimTime, u64), Due)> = Vec::new();
        while done < self.config.due_per_step {
            let Some((&key, _)) = self.due.iter().next() else { break };
            if key.0 > self.now {
                break;
            }
            let due = self.due.remove(&key).unwrap();
            if let Due::Contact(_) = due {
                if contacts >= self.config.contacts_per_step {
                    self.metrics.contacts_deferred += 1;
                    skipped.push((key, due));
                    continue;
                }
                contacts += 1;
            }
            done += 1;
            self.metrics.due_processed += 1;
            let what = format!("{due:?}").split([' ', '(', '{']).next().unwrap_or("").to_string();
            let t0 = std::time::Instant::now();
            self.run_due(due, key.0);
            let ms = t0.elapsed().as_secs_f32() * 1e3;
            let k = kinds.entry(what.clone()).or_default();
            k.0 += 1;
            k.1 += ms;
            if ms > 2.0 && self.metrics.slow_units.len() < 200 {
                self.metrics.slow_units.push((self.now, what, ms));
            }
        }
        // Deferred contacts wait for the next step, in their original order.
        for (k, d) in skipped {
            self.due.insert(k, d);
        }
        let total = t_step.elapsed().as_secs_f32() * 1e3;
        if total > self.metrics.slowest_step.1 {
            let parts: Vec<String> = kinds.iter().map(|(k, (n, ms))| format!("{k} x{n} {ms:.1}ms")).collect();
            self.metrics.slowest_step = (self.now, total, format!("walk {t_walk:.1}ms, grid {t_grid:.1}ms, {}", parts.join(", ")));
        }
        let waiting: Vec<i64> = self.due.range(..(self.now, u64::MAX)).map(|(k, _)| k.0.0).collect();
        self.metrics.due_backlog = waiting.len();
        self.metrics.due_lag = waiting.first().map_or(0, |t| self.now.0 - t);
    }

    fn run_due(&mut self, due: Due, at: SimTime) {
        match due {
            Due::Reconsider(a) => {
                if self.agents.get(&a).is_some_and(|x| x.intent.until == at) {
                    self.reconsider(a);
                }
            }
            Due::Wake(a) => self.reconsider(a),
            Due::Contact(a) => self.contact(a),
            Due::Fire => self.start_fire(),
            Due::Alarm { fire, by } => self.alarm(fire, by),
            Due::Perceive { from } => self.perceive(from),
            Due::Messenger { claim, by, home, event } => self.messenger(claim, by, home, event),
            Due::Accusation { fire } => self.accusation(fire),
            Due::Rations => self.rations(),
            Due::Council => self.council_meeting(),
            Due::CouncilFallback { since } => self.council_fallback(since),
            Due::CloseBallot(b) => self.close_ballot(b),
            Due::Deadline(c) => self.deadline(c),
            Due::OfferCheck(o) => self.offer_check(o),
            Due::Leave(a) => self.leave(a),
            Due::Return(a) => self.come_back(a),
            Due::Depart(a) => self.depart(a),
        }
    }

    // ── Knowledge delivery ──────────────────────────────────────────────

    pub fn new_evidence(&mut self, kind: EvidenceKind, content: Observation, origin: EventId, place: LocationId, visibility: Visibility) -> EvidenceId {
        self.new_evidence_at(kind, content, origin, place, visibility, self.now, None)
    }

    /// Evidence observed at `at` (perception processed a little later), the
    /// observer standing at `from` (or where they are now, if None).
    #[allow(clippy::too_many_arguments)]
    pub fn new_evidence_at(&mut self, kind: EvidenceKind, content: Observation, origin: EventId, place: LocationId, visibility: Visibility, at: SimTime, observer_pos: Option<[f32; 2]>) -> EvidenceId {
        let id = self.ids.evidence();
        let from = match visibility {
            Visibility::Witness(w) => observer_pos.or_else(|| self.agents.get(&w).map(|a| a.pos)).and_then(|p| self.graph.at_pos(p)),
            Visibility::OnSite { .. } => None,
        };
        let e = EvidenceRecord { id, kind, content, origin, place, from, at, visibility };
        self.evidence.insert(id, e.clone());
        self.changes.push(Change::Evidence(e));
        id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_claim(&mut self, issuer: AgentId, content: Observation, cites: Option<EvidenceId>, institution: Option<GroupId>, witnessed: Option<(LocationId, SimTime)>, words: Option<String>, related: Vec<ClaimId>) -> ClaimId {
        let id = self.ids.claim();
        let family = cites.map_or(Family::Claim(id), Family::Evidence);
        let c = Claim { id, content, issuer, institution, cites, family, at: self.now, witnessed, related, words };
        self.claims.insert(id, c.clone());
        self.changes.push(Change::Claim(c));
        id
    }

    /// The claim a person makes in reporting their own evidence (one per
    /// piece of evidence, however often they repeat it).
    pub fn testimony_for(&mut self, issuer: AgentId, e: EvidenceId) -> ClaimId {
        if let Some(c) = self.testimony.get(&(issuer, e)) {
            return *c;
        }
        let ev = self.evidence[&e].clone();
        // Only an account that puts its teller at the scene can be checked
        // against where they were seen (smoke is seen from anywhere).
        let witnessed = match ev.content {
            Observation::PersonSeen { at_scene: true, .. } | Observation::ActSeen { .. } => ev.from.map(|f| (f, ev.at)),
            _ => None,
        };
        let c = self.new_claim(issuer, ev.content, Some(e), None, witnessed, None, vec![]);
        self.testimony.insert((issuer, e), c);
        c
    }

    fn family_of(&self, item: Item) -> Family {
        match item {
            Item::Evidence(e) => self.evidence[&e].family(),
            Item::Claim(c) => self.claims[&c].family,
        }
    }

    /// Deliver an item to a person. None if this exact delivery already
    /// happened (same item from the same speaker): receipts are idempotent.
    pub fn expose(&mut self, recipient: AgentId, item: Item, channel: Channel, speaker: Option<AgentId>, institution: Option<GroupId>) -> Option<ExposureId> {
        if !self.agents.get(&recipient).is_some_and(|a| a.alive()) {
            return None;
        }
        if !self.delivered.insert((recipient, item, speaker)) {
            return None;
        }
        let id = self.ids.exposure();
        let seq = self.ids.seq();
        let family = self.family_of(item);
        let x = Exposure { id, recipient, item, at: self.now, channel, speaker, institution, family, seq };
        self.exposures.insert(id, x.clone());
        self.changes.push(Change::Exposure(x));
        self.metrics.exposures += 1;
        // Index it for evaluation.
        let d = self.agents[&recipient].disposition;
        let (route, content, issuer, claim) = match item {
            Item::Evidence(e) => {
                let ev = &self.evidence[&e];
                let route = match speaker {
                    Some(by) if by != recipient => Route::Shown { by },
                    _ => Route::Direct,
                };
                let issuer = match ev.visibility {
                    Visibility::Witness(w) => w,
                    _ => recipient,
                };
                (route, ev.content, issuer, None)
            }
            Item::Claim(c) => {
                let cl = &self.claims[&c];
                (Route::Told { issuer: cl.issuer, by: speaker }, cl.content, cl.issuer, Some(c))
            }
        };
        // One's own claims add nothing: their evidence is already held.
        let base = if claim.is_some() && issuer == recipient {
            vec![]
        } else {
            supports(&content, recipient, issuer, &d, self, &self.config.beliefs).into_iter().map(|(p, v, r)| (p, v, r.to_string())).collect()
        };
        let mut props: Vec<Prop> = base.iter().map(|(p, _, _)| *p).collect();
        self.held.entry(recipient).or_default().push(Held { exposure: id, seq, item, family, route, claim, base });
        // Testimony checks: a claim with a story can be contradicted by an
        // alibi or one's own knowledge, and new observations can contradict
        // stories already held.
        if let Some(c) = claim
            && self.claims[&c].witnessed.is_some()
        {
            props.push(Prop::TestimonyFalse { claim: c });
        }
        if matches!(content, Observation::PersonSeen { .. } | Observation::ActSeen { .. } | Observation::OwnAct { .. }) {
            for h in &self.held[&recipient] {
                if let Some(c) = h.claim
                    && self.claims[&c].witnessed.is_some()
                {
                    props.push(Prop::TestimonyFalse { claim: c });
                }
            }
        }
        props.sort();
        props.dedup();
        self.followups.push_back(Followup::Recompute { agent: recipient, props, reason: RevisionReason::Exposure(id) });
        Some(id)
    }

    // ── Beliefs ─────────────────────────────────────────────────────────

    /// Props whose contributions came through `of` for `agent`.
    fn props_through(&self, agent: AgentId, of: AgentId) -> Vec<Prop> {
        let mut out: Vec<Prop> = Vec::new();
        for h in self.held.get(&agent).into_iter().flatten() {
            let via = match h.route {
                Route::Direct => false,
                Route::Shown { by } => by == of,
                Route::Told { issuer, by } => issuer == of || by == Some(of),
            };
            if via {
                out.extend(h.base.iter().map(|b| b.0));
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn discredited(&self, agent: AgentId, c: ClaimId) -> bool {
        self.confidence(agent, &Prop::TestimonyFalse { claim: c }).is_some_and(|v| v >= self.config.beliefs.discredit)
    }

    /// Synthetic supports for "that testimony was false": an alibi for its
    /// issuer at the time they claim to have seen it, or one's own contrary
    /// knowledge.
    fn story_checks(&self, agent: AgentId, c: ClaimId) -> Vec<Held> {
        let Some(claim) = self.claims.get(&c) else { return vec![] };
        let Some((place, at)) = claim.witnessed else { return vec![] };
        let w = self.config.beliefs.story_contradicted;
        let mut out = Vec::new();
        for h in self.held.get(&agent).into_iter().flatten() {
            if h.claim == Some(c) {
                continue;
            }
            let content = match h.item {
                Item::Evidence(e) => self.evidence[&e].content,
                Item::Claim(k) => self.claims[&k].content,
            };
            // When the thing was seen (not when it was retold).
            let item_time = match h.item {
                Item::Evidence(e) => self.evidence[&e].at,
                Item::Claim(k) => {
                    let k = &self.claims[&k];
                    k.cites.map(|e| self.evidence[&e].at).or(k.witnessed.map(|w| w.1)).unwrap_or(k.at)
                }
            };
            let contradicts = match (content, claim.content) {
                (Observation::PersonSeen { who, place: p, .. }, _) => who == claim.issuer && p != place && (item_time.since(at)).abs() <= 6 * MINUTE,
                (Observation::OwnAct { .. }, Observation::ActSeen { who, .. }) => who != agent,
                (Observation::ActSeen { who: a, .. }, Observation::ActSeen { who: b, .. }) => a != b,
                _ => false,
            };
            if contradicts {
                let mut s = h.clone();
                s.base = vec![(Prop::TestimonyFalse { claim: c }, w, "their story doesn't fit".into())];
                out.push(s);
            }
        }
        out
    }

    /// Generalizations: belief that a group is dangerous, from the
    /// holder's own beliefs about its members (one derived family each).
    fn derived(&self, agent: AgentId, prop: &Prop) -> Vec<Contribution> {
        let Prop::GroupDangerous { group } = *prop else { return vec![] };
        let Some(g) = self.groups.get(&group) else { return vec![] };
        let d = self.agents[&agent].disposition;
        let mut out = Vec::new();
        let beliefs = self.beliefs.get(&agent);
        for m in g.current(self.now) {
            let Some(bs) = beliefs else { break };
            for (p, b) in bs.range(Prop::Caused { who: m, event: EventId(0) }..=Prop::Caused { who: m, event: EventId(u32::MAX) }) {
                let Prop::Caused { event, .. } = p else { continue };
                let deliberate = bs.get(&Prop::Deliberate { event: *event }).map_or(0.0, |b| b.confidence);
                let affection = self.edge(agent, m).affection.max(0.0);
                let v = (d.generalize * 3.0 * b.confidence * deliberate - affection).clamp(0.0, 3.0);
                if v > 0.01 {
                    out.push(Contribution { family: Family::Derived(*p), value: v, exposures: vec![], rule: "generalized from one member".into() });
                }
            }
        }
        out
    }

    /// Re-evaluate `props` for `agent`, recording revisions and their
    /// consequences (group summaries, relationship levels, cascades).
    pub fn recompute(&mut self, agent: AgentId, mut props: Vec<Prop>, reason: RevisionReason) {
        if !self.agents.contains_key(&agent) || props.is_empty() {
            return;
        }
        // Testimony checks first: they decide what is discredited.
        props.sort_by_key(|p| !matches!(p, Prop::TestimonyFalse { .. }));
        let mut queue: VecDeque<Prop> = props.into();
        let mut seen: BTreeSet<Prop> = BTreeSet::new();
        let mut changed_cause = BTreeSet::new();
        let d = self.agents[&agent].disposition;
        let groups = self.groups_of(agent);
        let empty: Vec<Held> = Vec::new();
        while let Some(prop) = queue.pop_front() {
            if !seen.insert(prop) {
                continue;
            }
            // (Borrowed, not copied: a person's holdings can be long.)
            let extra = if let Prop::TestimonyFalse { claim } = prop { self.story_checks(agent, claim) } else { vec![] };
            let held = self.held.get(&agent).unwrap_or(&empty);
            let trust = TrustOf { sim: self, holder: agent };
            let derived = self.derived(agent, &prop);
            let discredited = |c: ClaimId| self.discredited(agent, c);
            let (score, conf, contributions, discounted) = evaluate_with(&prop, held, &extra, &d, &trust, &discredited, derived, &self.config.beliefs);
            let pressure = {
                let mut speakers = BTreeSet::new();
                for h in held.iter().chain(&extra) {
                    if let Route::Told { issuer, by } = h.route
                        && h.base.iter().any(|(p, v, _)| *p == prop && *v > 0.0)
                    {
                        speakers.insert(by.unwrap_or(issuer));
                    }
                }
                (speakers.len() as f32 * 0.15).min(1.0)
            };
            let before = self.beliefs.get(&agent).and_then(|b| b.get(&prop)).cloned();
            if contributions.is_empty() && before.is_none() && discounted.is_empty() {
                // Nothing bears on it and it was never held: still unaware.
                continue;
            }
            let moved = before.as_ref().is_none_or(|b| (b.confidence - conf).abs() >= self.config.beliefs.epsilon || b.contributions.len() != contributions.len() || b.discounted != discounted);
            if !moved {
                // Same evidential state: no new revision, but keep the list
                // of exposures behind each contribution current.
                if let Some(b) = self.beliefs.get_mut(&agent).and_then(|b| b.get_mut(&prop)) {
                    b.pressure = pressure;
                    b.contributions = contributions;
                }
                continue;
            }
            let rid = self.ids.revision();
            let seq = self.ids.seq();
            let rev = BeliefRevision {
                id: rid,
                agent,
                prop,
                before: before.as_ref().map(|b| b.confidence),
                after: conf,
                prior: prior(&prop, &d),
                contributions: contributions.clone(),
                reason,
                previous: before.as_ref().and_then(|b| b.revision),
                at: self.now,
                seq,
            };
            self.revisions.push(rev.clone());
            self.changes.push(Change::Revision(rev));
            self.metrics.revisions += 1;
            let was_discredit = before.as_ref().is_some_and(|b| b.confidence >= self.config.beliefs.discredit);
            self.beliefs
                .entry(agent)
                .or_default()
                .insert(prop, BeliefState { prior: prior(&prop, &d), score, confidence: conf, contributions, revision: Some(rid), pressure, discounted });
            self.summaries.on_belief(agent, &groups, prop, conf);
            match prop {
                Prop::TestimonyFalse { claim } => {
                    let now_discredit = conf >= self.config.beliefs.discredit;
                    if now_discredit != was_discredit {
                        // What that claim supported is re-weighed.
                        let props: Vec<Prop> = self.held[&agent].iter().filter(|h| h.claim == Some(claim)).flat_map(|h| h.base.iter().map(|b| b.0)).collect();
                        queue.extend(props);
                    }
                    let issuer = self.claims[&claim].issuer;
                    if issuer != agent {
                        self.level(agent, issuer, Effect::LieExposed, Cause::Claim(claim), conf, LIE_ON, LIE_OFF);
                    }
                }
                Prop::Caused { who, event } => {
                    changed_cause.insert(who);
                    if who != agent {
                        self.level(agent, who, Effect::Suspects, Cause::Belief(event), conf, SUSPECT_ON, SUSPECT_OFF);
                    }
                }
                Prop::Deliberate { .. } => {
                    changed_cause.extend(self.agents.values().filter(|a| a.kind == AgentKind::Visitor).map(|a| a.id));
                }
                _ => {}
            }
            // Unresolved conflict about the fire: worth a moment's reflection
            // (once in six hours at most; never polled for everyone).
            if matches!(prop, Prop::Caused { .. } | Prop::Deliberate { .. } | Prop::TestimonyFalse { .. }) {
                let b = &self.beliefs[&agent][&prop];
                let pro: f32 = b.contributions.iter().filter(|c| c.value > 0.0).map(|c| c.value).sum();
                let con: f32 = -b.contributions.iter().filter(|c| c.value < 0.0).map(|c| c.value).sum::<f32>();
                let due = self.last_reflection.get(&agent).is_none_or(|t| self.now.since(*t) >= 6 * HOUR);
                if pro >= 1.0 && con >= 1.0 && due && self.agents[&agent].kind != AgentKind::Player {
                    self.last_reflection.insert(agent, self.now);
                    self.request(agent, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.7);
                }
            }
            // Generalizations follow beliefs about members.
            if matches!(prop, Prop::Caused { .. } | Prop::Deliberate { .. }) {
                for g in self.groups.values().filter(|g| g.kind == GroupKind::NeighbourTown) {
                    if g.members.iter().any(|m| changed_cause.contains(&m.agent)) {
                        queue.push_back(Prop::GroupDangerous { group: g.id });
                        seen.remove(&Prop::GroupDangerous { group: g.id });
                    }
                }
            }
        }
    }

    /// Hold or release a level effect from a belief's confidence.
    #[allow(clippy::too_many_arguments)]
    fn level(&mut self, subject: AgentId, target: AgentId, effect: Effect, cause: Cause, conf: f32, on: f32, off: f32) {
        let key = EffectKey { subject, target: Target::Agent(target), effect, cause };
        let held = self.rels.levels.contains(&key);
        let want = if held { conf > off } else { conf >= on };
        let seq = Seq(self.ids.seq + 1);
        let fresh = self.fresh_edge(subject, target);
        if self.rels.set_level(key, want, self.now, seq, || fresh) {
            self.ids.seq();
            self.changes.push(Change::Effect(self.rels.log.last().unwrap().clone()));
            self.followups.push_back(Followup::Trust { agent: subject, of: target });
        }
    }

    /// A one-shot relationship effect from a verified action.
    pub fn effect(&mut self, subject: AgentId, target: AgentId, effect: Effect, cause: Cause) {
        if subject == target {
            return;
        }
        let key = EffectKey { subject, target: Target::Agent(target), effect, cause };
        let seq = Seq(self.ids.seq + 1);
        let fresh = self.fresh_edge(subject, target);
        if self.rels.apply(key, self.now, seq, || fresh) {
            self.ids.seq();
            self.changes.push(Change::Effect(self.rels.log.last().unwrap().clone()));
            self.followups.push_back(Followup::Trust { agent: subject, of: target });
        }
    }

    pub fn episode(&mut self, owner: AgentId, topic: Topic, people: Vec<AgentId>, events: Vec<EventId>, exposures: Vec<ExposureId>, summary: String, importance: f32) {
        let id = self.ids.episode();
        let place = self.agents[&owner].node;
        let e = Episode { id, owner, from: self.now, to: self.now, place, topic, people, events, exposures, summary, importance, commitments: vec![], reflected: None };
        self.episodes.entry(owner).or_default().push(e.clone());
        self.changes.push(Change::Episode(e));
    }

    /// After loading a save: reasoning that was queued or in flight can't
    /// be answered by this process. It is expired (never re-run), so an
    /// action it might have proposed can't happen twice or late.
    pub fn resume_after_load(&mut self) -> usize {
        let pending: Vec<JobId> = self.jobs.keys().copied().collect();
        for j in &pending {
            self.jobs.remove(j);
            self.jobs_done.insert(*j);
        }
        pending.len()
    }

    // ── Hashing ─────────────────────────────────────────────────────────

    /// Hash of the whole social state (checkpoints, replay comparison).
    pub fn state_hash(&self) -> u64 {
        fnv64(&serde_json::to_vec(self).expect("social state serializes"))
    }
}
