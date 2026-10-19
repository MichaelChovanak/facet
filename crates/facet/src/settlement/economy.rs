//! The settlement's single economic ledger: grain, firewood and coins.
//!
//! Engine materials and weapons stay in `inventory::Inventory`; nothing
//! here mirrors them. Every change is a [`Transaction`] of balanced legs:
//! goods come into being from `Owner::World` (work, a trader's stock) and
//! leave to `Owner::Consumed` or `Owner::Destroyed`, so the sum over all
//! owners is always zero and trades conserve goods exactly. A transaction
//! carries an idempotency key; a second attempt with the same key is a
//! no-op.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::ids::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Good {
    Grain,
    Firewood,
    Coins,
}

impl Good {
    pub const ALL: [Good; 3] = [Good::Grain, Good::Firewood, Good::Coins];
    pub fn name(self) -> &'static str {
        match self {
            Good::Grain => "grain",
            Good::Firewood => "firewood",
            Good::Coins => "coins",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Owner {
    Agent(AgentId),
    Group(GroupId),
    /// Where produced goods come from.
    World,
    /// Eaten or burned as fuel.
    Consumed,
    /// Lost (the fire).
    Destroyed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leg {
    pub from: Owner,
    pub to: Owner,
    pub good: Good,
    pub qty: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TxKind {
    Trade,
    Work,
    Eat,
    Ration,
    Wage,
    Gift,
    Fire,
    Stock,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    pub id: TxId,
    pub kind: TxKind,
    pub legs: Vec<Leg>,
    pub at: SimTime,
    pub seq: Seq,
    pub key: String,
    /// The people who took part (for promises and relationships).
    pub parties: Vec<AgentId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TxError {
    Duplicate,
    Insufficient { owner: Owner, good: Good, have: i64, need: i64 },
    BadQuantity,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(with = "crate::settlement::ids::pairs")]
    pub balances: BTreeMap<(Owner, Good), i64>,
    pub txs: Vec<Transaction>,
    pub keys: BTreeSet<String>,
}

fn sink(o: Owner) -> bool {
    matches!(o, Owner::World | Owner::Consumed | Owner::Destroyed)
}

impl Ledger {
    pub fn balance(&self, o: Owner, g: Good) -> i64 {
        self.balances.get(&(o, g)).copied().unwrap_or(0)
    }

    /// Check every leg against balances (after earlier legs), then apply
    /// them all, or nothing.
    pub fn commit(&mut self, id: TxId, kind: TxKind, legs: Vec<Leg>, key: String, parties: Vec<AgentId>, at: SimTime, seq: Seq) -> Result<&Transaction, TxError> {
        if self.keys.contains(&key) {
            return Err(TxError::Duplicate);
        }
        let mut after: BTreeMap<(Owner, Good), i64> = BTreeMap::new();
        for leg in &legs {
            if leg.qty <= 0 {
                return Err(TxError::BadQuantity);
            }
            let have = *after.entry((leg.from, leg.good)).or_insert_with(|| self.balance(leg.from, leg.good));
            if !sink(leg.from) && have < leg.qty {
                return Err(TxError::Insufficient { owner: leg.from, good: leg.good, have, need: leg.qty });
            }
            *after.get_mut(&(leg.from, leg.good)).unwrap() -= leg.qty;
            *after.entry((leg.to, leg.good)).or_insert_with(|| self.balance(leg.to, leg.good)) += leg.qty;
        }
        for (k, v) in after {
            self.balances.insert(k, v);
        }
        self.keys.insert(key.clone());
        self.txs.push(Transaction { id, kind, legs, at, seq, key, parties });
        Ok(self.txs.last().unwrap())
    }

    /// Sum of every balance of a good, sinks included: always zero.
    pub fn net(&self, g: Good) -> i64 {
        self.balances.iter().filter(|((_, gg), _)| *gg == g).map(|(_, v)| v).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OfferStatus {
    Open,
    /// Waiting on an escort (the escort rule).
    Delayed,
    Accepted(TxId),
    Refused,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub id: OfferId,
    pub from: AgentId,
    pub to: AgentId,
    /// What `from` gives.
    pub give: (Good, i64),
    /// What `from` wants back.
    pub get: (Good, i64),
    pub at: SimTime,
    pub expires: SimTime,
    pub status: OfferStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommitmentStatus {
    Open,
    Fulfilled { tx: TxId },
    Breached { at: SimTime },
    /// A party died or left.
    Suspended { at: SimTime },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commitment {
    pub id: CommitmentId,
    pub promiser: AgentId,
    pub promisee: AgentId,
    /// Deliver this much of a good (to the promisee or their household).
    pub good: Good,
    pub qty: i64,
    pub delivered: i64,
    pub deadline: SimTime,
    pub status: CommitmentStatus,
    pub created: EventId,
    pub resolved: Option<EventId>,
}

/// Trade outcomes, counted separately.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TradeStats {
    pub attempted: u32,
    pub completed: u32,
    pub delayed: u32,
    pub refused: u32,
    pub expired: u32,
    /// Goods moved in completed trades (all goods, both directions).
    pub volume: i64,
    /// Guard time spent escorting (simulated minutes).
    pub escort_minutes: i64,
    /// Completed trades by day.
    pub by_day: BTreeMap<i64, u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trades_are_atomic_conserving_and_idempotent() {
        let mut l = Ledger::default();
        let (a, b) = (Owner::Agent(AgentId(1)), Owner::Agent(AgentId(2)));
        l.commit(TxId(1), TxKind::Stock, vec![Leg { from: Owner::World, to: a, good: Good::Grain, qty: 5 }, Leg { from: Owner::World, to: b, good: Good::Coins, qty: 3 }], "seed".into(), vec![], SimTime(0), Seq(1)).unwrap();
        let trade = vec![Leg { from: a, to: b, good: Good::Grain, qty: 2 }, Leg { from: b, to: a, good: Good::Coins, qty: 3 }];
        l.commit(TxId(2), TxKind::Trade, trade.clone(), "t1".into(), vec![], SimTime(0), Seq(2)).unwrap();
        assert_eq!(l.commit(TxId(3), TxKind::Trade, trade, "t1".into(), vec![], SimTime(0), Seq(3)).unwrap_err(), TxError::Duplicate);
        // Insufficient on the second leg: nothing moves.
        let short = vec![Leg { from: a, to: b, good: Good::Grain, qty: 1 }, Leg { from: b, to: a, good: Good::Coins, qty: 1 }];
        assert!(matches!(l.commit(TxId(4), TxKind::Trade, short, "t2".into(), vec![], SimTime(0), Seq(4)), Err(TxError::Insufficient { .. })));
        assert_eq!((l.balance(a, Good::Grain), l.balance(b, Good::Grain)), (3, 2));
        for g in Good::ALL {
            assert_eq!(l.net(g), 0);
        }
    }
}
