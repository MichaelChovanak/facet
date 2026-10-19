//! Persistent identities, the two clocks' units, and seeded random streams.
//!
//! Every settlement record is named by a typed, monotonic ID allocated from
//! [`IdAlloc`] (saved with the world). A Bevy `Entity` is only a runtime
//! binding to one of these (see `plugin`); losing the entity never loses
//! the person.

use serde::{Deserialize, Serialize};

macro_rules! id {
    ($(#[$m:meta])* $name:ident, $prefix:literal) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u32);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }
    };
}

id!(/// A person: resident, visitor or the player.
    AgentId, "a");
id!(/// A household, the council, a town.
    GroupId, "g");
id!(/// A logical place on the waypoint graph.
    LocationId, "l");
id!(/// A world event in the journal.
    EventId, "ev");
id!(/// A piece of observable evidence.
    EvidenceId, "e");
id!(/// Someone's assertion of a proposition.
    ClaimId, "c");
id!(/// An enacted (or repealed) rule.
    PolicyId, "p");
id!(/// A council ballot.
    BallotId, "b");
id!(/// A reasoning job.
    JobId, "j");
id!(/// An economic transaction.
    TxId, "tx");
id!(/// A promise between people.
    CommitmentId, "pr");
id!(/// One delivery of evidence or a claim to one person.
    ExposureId, "x");
id!(/// One step in a belief's history.
    RevisionId, "r");
id!(/// A remembered stretch of experience.
    EpisodeId, "ep");
id!(/// A pending trade offer.
    OfferId, "o");

/// Stable simulation sequence number: orders every committed mutation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Seq(pub u64);

/// Simulation time in milliseconds since the scenario's day 1, 00:00.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SimTime(pub i64);

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

impl SimTime {
    /// Day `d` (from 1) at `h:m`.
    pub const fn at(day: i64, hour: i64, minute: i64) -> Self {
        SimTime((day - 1) * DAY + hour * HOUR + minute * MINUTE)
    }
    pub fn day(self) -> i64 {
        self.0.div_euclid(DAY) + 1
    }
    /// Hours into the day (fractional).
    pub fn hour_of_day(self) -> f32 {
        self.0.rem_euclid(DAY) as f32 / HOUR as f32
    }
    pub fn plus(self, ms: i64) -> Self {
        SimTime(self.0 + ms)
    }
    pub fn since(self, earlier: SimTime) -> i64 {
        self.0 - earlier.0
    }
    /// "day 2 12:05"
    pub fn label(self) -> String {
        let m = self.0.rem_euclid(DAY) / MINUTE;
        format!("day {} {:02}:{:02}", self.day(), m / 60, m % 60)
    }
}

/// Monotonic counters for every ID kind. Saved with the world.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IdAlloc {
    pub agent: u32,
    pub group: u32,
    pub location: u32,
    pub event: u32,
    pub evidence: u32,
    pub claim: u32,
    pub policy: u32,
    pub ballot: u32,
    pub job: u32,
    pub tx: u32,
    pub commitment: u32,
    pub exposure: u32,
    pub revision: u32,
    pub episode: u32,
    pub offer: u32,
    pub seq: u64,
}

macro_rules! alloc {
    ($fn:ident, $field:ident, $ty:ident) => {
        pub fn $fn(&mut self) -> $ty {
            self.$field += 1;
            $ty(self.$field)
        }
    };
}

impl IdAlloc {
    alloc!(agent, agent, AgentId);
    alloc!(group, group, GroupId);
    alloc!(location, location, LocationId);
    alloc!(event, event, EventId);
    alloc!(evidence, evidence, EvidenceId);
    alloc!(claim, claim, ClaimId);
    alloc!(policy, policy, PolicyId);
    alloc!(ballot, ballot, BallotId);
    alloc!(job, job, JobId);
    alloc!(tx, tx, TxId);
    alloc!(commitment, commitment, CommitmentId);
    alloc!(exposure, exposure, ExposureId);
    alloc!(revision, revision, RevisionId);
    alloc!(episode, episode, EpisodeId);
    alloc!(offer, offer, OfferId);

    pub fn seq(&mut self) -> Seq {
        self.seq += 1;
        Seq(self.seq)
    }
}

/// A seeded stream (SplitMix64). Each subsystem draws from its own stream
/// so adding draws in one never shifts another's sequence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stream(pub u64);

impl Stream {
    pub fn new(seed: u64, name: &str) -> Self {
        let mut h = 0xcbf2_9ce4_8422_2325u64 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for b in name.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        Stream(h)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
    /// Uniform in 0..n (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

/// The settlement's random streams, one per subsystem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Streams {
    pub routine: Stream,
    pub contact: Stream,
    pub economy: Stream,
    pub council: Stream,
    pub mock: Stream,
}

impl Streams {
    pub fn new(seed: u64) -> Self {
        Self {
            routine: Stream::new(seed, "routine"),
            contact: Stream::new(seed, "contact"),
            economy: Stream::new(seed, "economy"),
            council: Stream::new(seed, "council"),
            mock: Stream::new(seed, "mock"),
        }
    }
}

/// Serde adapter: a map with structured keys (tuples, enums) as a list of
/// `[key, value]` pairs, so JSON can hold it.
pub mod pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(m: &BTreeMap<K, V>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter())
    }

    pub fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<K, V>, D::Error> {
        Ok(Vec::<(K, V)>::deserialize(d)?.into_iter().collect())
    }
}

/// Serde adapter: a map of maps whose inner keys are structured.
pub mod nested_pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<K: Serialize, K2: Serialize, V: Serialize, S: Serializer>(m: &BTreeMap<K, BTreeMap<K2, V>>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter().map(|(k, inner)| (k, inner.iter().collect::<Vec<_>>())))
    }

    #[allow(clippy::type_complexity)]
    pub fn deserialize<'de, K: Deserialize<'de> + Ord, K2: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<K, BTreeMap<K2, V>>, D::Error> {
        Ok(Vec::<(K, Vec<(K2, V)>)>::deserialize(d)?.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect())
    }
}

/// 64-bit FNV-1a: social-state checkpoint hashes and provider input hashes.
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_are_independent_and_repeatable() {
        let mut a = Streams::new(7);
        let mut b = Streams::new(7);
        let xs: Vec<u64> = (0..5).map(|_| a.routine.next_u64()).collect();
        // Drawing from another stream first changes nothing in this one.
        for _ in 0..9 {
            b.contact.next_u64();
        }
        let ys: Vec<u64> = (0..5).map(|_| b.routine.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(Streams::new(8).routine.next_u64(), Streams::new(7).routine.next_u64());
    }

    #[test]
    fn sim_time_labels() {
        let t = SimTime::at(2, 12, 5);
        assert_eq!(t.day(), 2);
        assert_eq!(t.label(), "day 2 12:05");
        assert!((t.hour_of_day() - 12.0833).abs() < 1e-3);
    }

    #[test]
    fn ids_are_monotonic_and_round_trip() {
        let mut ids = IdAlloc::default();
        let a = ids.agent();
        let b = ids.agent();
        assert!(b > a);
        let json = serde_json::to_string(&ids).unwrap();
        let back: IdAlloc = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ids);
    }
}
