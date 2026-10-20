//! The ordered journal, reducer inputs, actions and the changes a committed
//! transaction produces.
//!
//! A [`WorldEvent`] is a record of what happened; it may carry privileged
//! cause information ([`Privileged`]) that no person's context ever sees.
//! What people know comes only from exposures (`knowledge`).

use serde::{Deserialize, Serialize};

use super::beliefs::BeliefRevision;
use super::economy::{Commitment, Good, Offer, Transaction};
use super::groups::{Ballot, Policy, Proposal, PublicPosition};
use super::ids::*;
use super::knowledge::*;
use super::relationships::EffectRecord;
use super::world::Intent;

/// Record schema (state layout and reducer rules). Saves and recordings
/// from another version are refused: replay is only faithful under the
/// reducer that recorded it. 2: indexes, chunked fire perception, transcript
/// checkpoints. 3: replies are validated part by part. 4: asking the player
/// for testimony is only a question. 5: the player is known by their look,
/// a day log, trade offered only when the talk is of trade. 6: a talk
/// with the player is remembered by the rules.
pub const SCHEMA_VERSION: u32 = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Spawned,
    Arrived,
    Departed,
    Returned,
    Attack { damage: f32 },
    Death,
    Work,
    Eat,
    Trade { tx: TxId },
    TradeOffered { offer: OfferId },
    TradeRefused { offer: OfferId },
    TradeDelayed { offer: OfferId },
    Gift { tx: TxId },
    Promise { commitment: CommitmentId },
    PromiseFulfilled { commitment: CommitmentId },
    PromiseBroken { commitment: CommitmentId },
    PromiseSuspended { commitment: CommitmentId },
    /// A conversation: what was shared (exposures reference it).
    Conversation,
    Speech,
    Fire,
    Alarm,
    Announcement,
    Investigation,
    Escort,
    Proposal { ballot: BallotId },
    Vote { ballot: BallotId, yes: bool },
    PolicyEnacted { policy: PolicyId },
    PolicyRepealed { policy: PolicyId },
    BallotFailed { ballot: BallotId },
    RouteBlocked { from: LocationId, to: LocationId },
    Unreachable { goal: LocationId },
    /// A reasoning response passed validation and was applied.
    Reasoned { job: JobId },
    Accusation { claim: ClaimId },
}

/// Hidden truth attached to an event. Only the developer truth view reads
/// it; no context, template or mock decision may.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Privileged {
    pub fixture: String,
    pub cause: Option<AgentId>,
    pub deliberate: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldEvent {
    pub id: EventId,
    pub seq: Seq,
    pub at: SimTime,
    pub kind: EventKind,
    pub actors: Vec<AgentId>,
    pub place: Option<LocationId>,
    pub outcome: String,
    /// The event (or input) that led to it.
    pub cause: Option<EventId>,
    pub schema: u32,
    pub privileged: Option<Privileged>,
}

/// What a person can try to do. Every source (routine, reasoning, player,
/// group role) goes through the same validation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Travel { to: LocationId },
    Work,
    Rest,
    Eat,
    /// Attributed words (not evidence).
    Speak { to: AgentId, words: String },
    /// Share something one holds.
    ShareClaim { to: AgentId, item: Item },
    OfferTrade { to: AgentId, give: (Good, i64), get: (Good, i64) },
    AcceptTrade { offer: OfferId },
    RefuseTrade { offer: OfferId },
    MakePromise { to: AgentId, good: Good, qty: i64, deadline: SimTime },
    /// Hand over goods (fulfilling any matching promise).
    Give { to: AgentId, good: Good, qty: i64 },
    FulfillPromise { commitment: CommitmentId },
    /// Search a place one is at for traces.
    Investigate,
    /// Ask someone what they saw (they answer from what they hold).
    AskTestimony { of: AgentId },
    ProposePolicy { proposal: Proposal },
    Vote { ballot: BallotId, yes: bool },
}

impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Action::Travel { .. } => "Travel",
            Action::Work => "Work",
            Action::Rest => "Rest",
            Action::Eat => "Eat",
            Action::Speak { .. } => "Speak",
            Action::ShareClaim { .. } => "ShareClaim",
            Action::OfferTrade { .. } => "OfferTrade",
            Action::AcceptTrade { .. } => "AcceptTrade",
            Action::RefuseTrade { .. } => "RefuseTrade",
            Action::MakePromise { .. } => "MakePromise",
            Action::Give { .. } => "Give",
            Action::FulfillPromise { .. } => "FulfillPromise",
            Action::Investigate => "Investigate",
            Action::AskTestimony { .. } => "AskTestimony",
            Action::ProposePolicy { .. } => "ProposePolicy",
            Action::Vote { .. } => "Vote",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Player,
    Routine,
    Reasoning(JobId),
    Dev,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JobKind {
    Dialogue,
    Decision,
    Reflection,
}

impl JobKind {
    pub fn name(self) -> &'static str {
        match self {
            JobKind::Dialogue => "dialogue",
            JobKind::Decision => "decision",
            JobKind::Reflection => "reflection",
        }
    }
    pub fn background(self) -> bool {
        self != JobKind::Dialogue
    }
}

/// What a job is about (also its coalescing key with actor and kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum JobTopic {
    /// Reply in a conversation with this person.
    Conversation { with: AgentId },
    /// How to vote on a ballot.
    Vote { ballot: BallotId },
    /// Whether to propose the escort rule (or its repeal).
    Policy,
    /// Answer a trade offer.
    Trade { offer: OfferId },
    /// Consolidate what one knows about a topic.
    Reflect { topic: Topic },
}

/// A request for reasoning, made by the reducer; the scheduler decides if
/// and when it is dispatched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobRequest {
    pub id: JobId,
    pub actor: AgentId,
    pub kind: JobKind,
    pub topic: JobTopic,
    pub created: SimTime,
    pub seq: Seq,
    /// Priority inputs (0..1 each).
    pub consequence: f32,
    pub urgency: f32,
    pub novelty: f32,
}

/// A validated-or-not provider proposal, delivered to the reducer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposalIn {
    pub job: JobId,
    pub actor: AgentId,
    pub kind: JobKind,
    pub topic: JobTopic,
    /// Dependency versions the context was built against.
    pub versions: Vec<(String, u64)>,
    /// Context handles the response may cite, mapped to records.
    pub allowed: Vec<(String, Ref)>,
    pub response: Response,
    pub provider: String,
    pub model: String,
    pub input_hash: u64,
}

/// A record a context handle stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ref {
    Item(Item),
    Agent(AgentId),
    Offer(OfferId),
    Ballot(BallotId),
    Commitment(CommitmentId),
    Location(LocationId),
}

/// The response contract: optional speech, zero or one action, cited
/// handles, at most two memory proposals.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(default)]
    pub speech: Option<String>,
    #[serde(default)]
    pub action: Option<ProposedAction>,
    #[serde(default)]
    pub cites: Vec<String>,
    #[serde(default)]
    pub memory: Vec<MemoryProposal>,
    /// Parts of the model's reply that couldn't be read (noted by the
    /// parser, so the reducer can record them with the rest).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unparsed: Vec<String>,
}

/// An action as a model names it: handles, not record IDs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ProposedAction {
    ShareClaim { item: String, to: String },
    AcceptTrade { offer: String },
    RefuseTrade { offer: String },
    OfferTrade { to: String, give: String, give_qty: i64, get: String, get_qty: i64 },
    MakePromise { to: String, good: String, qty: i64, hours: i64 },
    Vote { ballot: String, yes: bool },
    ProposePolicy { proposal: String },
    Investigate,
    AskTestimony { of: String },
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoryProposal {
    /// "summary" or "interpretation".
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub cites: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dev {
    /// Start the scripted fire now (if it hasn't happened).
    TriggerFire,
}

/// Everything that can change social state. Applied in order; recorded for
/// replay with the tick it was applied after.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Input {
    /// Advance one social step. Rendered mode sends sampled positions
    /// (decimeters) of people whose body moved.
    Tick { positions: Vec<(AgentId, [i32; 2])> },
    /// Sampled positions (decimeters) without advancing time.
    Positions(Vec<(AgentId, [i32; 2])>),
    Arrived { agent: AgentId, node: LocationId },
    Blocked { agent: AgentId, from: LocationId, to: LocationId },
    Attack { attacker: Option<AgentId>, target: AgentId, damage: f32 },
    Death { agent: AgentId, pos: [i32; 2], by: Option<AgentId> },
    /// `key`: an idempotency key for the receipt (a resent input with the
    /// same key does nothing).
    Act { actor: AgentId, action: Action, source: Source, key: Option<String> },
    Proposal(Box<ProposalIn>),
    Dev(Dev),
}

/// What a committed transaction appended: for persistence, the UI and the
/// inspector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Event(WorldEvent),
    Evidence(EvidenceRecord),
    Claim(Claim),
    Exposure(Exposure),
    Revision(BeliefRevision),
    Effect(EffectRecord),
    Tx(Transaction),
    Offer(Offer),
    Commitment(Commitment),
    Ballot(Ballot),
    Policy(Policy),
    Public(PublicPosition),
    Episode(Episode),
    Job(JobRequest),
    Intent { agent: AgentId, intent: Intent },
    /// Words said aloud (attributed speech).
    Speech { speaker: AgentId, to: Vec<AgentId>, text: String, job: Option<JobId> },
    /// A proposal or action refused, and why.
    Rejected { actor: AgentId, what: String, reason: String, job: Option<JobId> },
}
