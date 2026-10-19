//! What can be known, and how it reaches people.
//!
//! - [`Prop`]: the finite proposition vocabulary (structured; display text
//!   is generated separately, per viewer).
//! - [`EvidenceRecord`]: observable content with an origin and a
//!   provenance family. A physical trace is distinct from a person's
//!   observation, and both are distinct from an assertion ([`Claim`]).
//! - [`Exposure`]: one delivery of one item to one person. Receipt is not
//!   endorsement: what the recipient makes of it is `beliefs`' business.
//! - [`Episode`]: a remembered stretch of experience, for retrieval.
//!
//! None of these carry privileged world truth. The cause of an event lives
//! only in the journal's privileged fields (`events::Privileged`).

use serde::{Deserialize, Serialize};

use super::ids::*;

/// The scenario's proposition vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Prop {
    /// A fire broke out at this place.
    FireOccurred { event: EventId },
    /// This person was at the fire's place when it broke out.
    Present { who: AgentId, event: EventId },
    /// This person started the fire.
    Caused { who: AgentId, event: EventId },
    /// The fire was set on purpose.
    Deliberate { event: EventId },
    /// This person belongs to that group.
    BelongsTo { who: AgentId, group: GroupId },
    /// That claim was false.
    TestimonyFalse { claim: ClaimId },
    /// That group (its people in general) is dangerous.
    GroupDangerous { group: GroupId },
    /// The escort rule is in force.
    EscortInForce,
}

impl Prop {
    /// The person a proposition is about, if any.
    pub fn subject(&self) -> Option<AgentId> {
        match *self {
            Prop::Present { who, .. } | Prop::Caused { who, .. } | Prop::BelongsTo { who, .. } => Some(who),
            _ => None,
        }
    }
    pub fn event(&self) -> Option<EventId> {
        match *self {
            Prop::FireOccurred { event } | Prop::Present { event, .. } | Prop::Caused { event, .. } | Prop::Deliberate { event } => Some(event),
            _ => None,
        }
    }
    pub fn topic(&self) -> Topic {
        match self {
            Prop::FireOccurred { .. } | Prop::Present { .. } | Prop::Caused { .. } | Prop::Deliberate { .. } | Prop::TestimonyFalse { .. } => Topic::Fire,
            Prop::BelongsTo { .. } | Prop::GroupDangerous { .. } => Topic::Outsiders,
            Prop::EscortInForce => Topic::Policy,
        }
    }
}

/// Coarse topic, for retrieval and coalescing reasoning jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Topic {
    Fire,
    Outsiders,
    Policy,
    Trade,
    Smalltalk,
}

/// How a fire was perceived.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Sight {
    Flames,
    Smoke,
}

/// A physical trace left at a scene. The trace says what can be seen in
/// it, not what caused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Trace {
    /// The granary's own lantern, smashed among the sacks, oil spilled.
    SmashedLantern { owner: AgentId },
    /// An oil flask stamped with a trader's mark, by the scorched wall.
    MarkedFlask { mark: AgentId },
    /// Scorched sacks and ash: the extent of the loss.
    Ashes,
}

/// Observable content. Everything here could be seen, found or said by a
/// person in the world.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Observation {
    /// Saw the fire (flames up close, smoke from afar).
    FireSeen { event: EventId, place: LocationId, sight: Sight },
    /// Saw this person at this place, `minutes` from the event (negative:
    /// before it). `at_scene`: the place is where the event happened.
    PersonSeen { who: AgentId, place: LocationId, event: EventId, minutes: i32, at_scene: bool },
    /// Saw this person start the fire; whether it looked deliberate.
    ActSeen { who: AgentId, event: EventId, deliberate: bool },
    /// One's own act (the actor's own memory of starting it).
    OwnAct { event: EventId, deliberate: bool },
    /// A trace found at a scene.
    Found { event: EventId, place: LocationId, trace: Trace },
    /// A bare assertion of a proposition (no observation behind it that the
    /// listener can see), e.g. "the council says the strangers are trouble".
    Asserts { prop: Prop, stance: bool },
}

impl Observation {
    pub fn event(&self) -> Option<EventId> {
        match *self {
            Observation::FireSeen { event, .. }
            | Observation::PersonSeen { event, .. }
            | Observation::ActSeen { event, .. }
            | Observation::OwnAct { event, .. }
            | Observation::Found { event, .. } => Some(event),
            Observation::Asserts { prop, .. } => prop.event(),
        }
    }
    /// People this observation names.
    pub fn people(&self) -> Vec<AgentId> {
        match *self {
            Observation::PersonSeen { who, .. } | Observation::ActSeen { who, .. } => vec![who],
            Observation::Found { trace: Trace::SmashedLantern { owner }, .. } => vec![owner],
            Observation::Found { trace: Trace::MarkedFlask { mark }, .. } => vec![mark],
            Observation::Asserts { prop, .. } => prop.subject().into_iter().collect(),
            _ => vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EvidenceKind {
    /// A thing at a place anyone investigating can find.
    Physical,
    /// One person's perception.
    Observation,
}

/// Who may come to hold a piece of evidence (besides by being told).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Visibility {
    /// Only its observer perceived it.
    Witness(AgentId),
    /// Anyone investigating this place from this time on can find it.
    OnSite { place: LocationId, from: SimTime },
}

/// The root an account ultimately comes from. Retellings share it; the
/// belief rules let each family contribute once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Family {
    Evidence(EvidenceId),
    /// An assertion with no observable evidence behind it: rooted in itself.
    Claim(ClaimId),
    /// A belief derived from the holder's own beliefs about another
    /// proposition (a generalization). Never a fresh independent root.
    Derived(Prop),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub id: EvidenceId,
    pub kind: EvidenceKind,
    pub content: Observation,
    /// The world event it came from.
    pub origin: EventId,
    /// What it is about (where the thing seen or found was).
    pub place: LocationId,
    /// Where the observer stood (None: a found trace, or between places).
    pub from: Option<LocationId>,
    pub at: SimTime,
    pub visibility: Visibility,
}

impl EvidenceRecord {
    pub fn family(&self) -> Family {
        Family::Evidence(self.id)
    }
}

/// Someone said something. The proposition is not thereby true.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub id: ClaimId,
    /// What the speaker asserts they saw or know.
    pub content: Observation,
    pub issuer: AgentId,
    /// Spoken on behalf of a group (an announcement).
    pub institution: Option<GroupId>,
    /// The evidence it reports (the issuer's own), if any.
    pub cites: Option<EvidenceId>,
    pub family: Family,
    pub at: SimTime,
    /// Where and when the issuer says they saw it (for checking the story).
    pub witnessed: Option<(LocationId, SimTime)>,
    /// Claims it answers or contradicts.
    pub related: Vec<ClaimId>,
    /// Freeform words that came with it (attributed speech, not evidence).
    pub words: Option<String>,
}

/// What an exposure delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Item {
    Evidence(EvidenceId),
    Claim(ClaimId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Channel {
    /// Perceived it directly.
    Perception,
    /// Found it by investigating a place.
    Investigation,
    /// Told in conversation.
    Conversation,
    /// Heard at a public announcement.
    Announcement,
    /// Brought by a messenger.
    Messenger,
    /// Shown or told by the player.
    Player,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exposure {
    pub id: ExposureId,
    pub recipient: AgentId,
    pub item: Item,
    pub at: SimTime,
    pub channel: Channel,
    /// Who delivered it (None: perceived or found oneself).
    pub speaker: Option<AgentId>,
    pub institution: Option<GroupId>,
    /// The item's original provenance.
    pub family: Family,
    pub seq: Seq,
}

/// A remembered stretch of experience: what retrieval ranks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub id: EpisodeId,
    pub owner: AgentId,
    pub from: SimTime,
    pub to: SimTime,
    pub place: LocationId,
    pub topic: Topic,
    pub people: Vec<AgentId>,
    pub events: Vec<EventId>,
    pub exposures: Vec<ExposureId>,
    pub summary: String,
    /// 0..1
    pub importance: f32,
    pub commitments: Vec<CommitmentId>,
    /// Set when a reflection wrote the summary: (model, version, sources).
    pub reflected: Option<Reflected>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reflected {
    pub provider: String,
    pub model: String,
    pub job: JobId,
    /// The evidence and claims it was built from.
    pub sources: Vec<Item>,
}
