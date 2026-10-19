//! The persistence boundary: committed social transactions go to a
//! [`Store`] in order; the store reports what it has durably acknowledged.
//!
//! [`MemoryStore`] keeps everything in memory (tests, the headless runs).
//! The SQLite store (`sqlite`) writes through one ordered writer thread.
//! The reducer never touches either: the plugin hands each committed
//! transaction (its input, the step it was applied after, and the changes it
//! produced) to the store.

use serde::{Deserialize, Serialize};

use super::events::{Change, Input};
use super::ids::Seq;

/// One committed social transaction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Committed {
    /// The last sequence number it allocated.
    pub seq: Seq,
    /// The step it was applied after (replay applies it at the same point).
    pub tick: u64,
    pub input: Input,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The writer queue is full: stop producing until it drains.
    Backpressure,
    /// The store failed; the message says how.
    Failed(String),
}

/// A transaction the store did not take, handed back with the reason.
#[derive(Debug)]
pub struct Refused {
    pub error: StoreError,
    pub tx: Committed,
}

pub trait Store: Send + Sync {
    /// Queue a committed transaction (in order). A refusal hands it back:
    /// on `Backpressure`, offer it again once the queue drains.
    fn append(&mut self, tx: Committed) -> Result<(), Refused>;
    /// The highest sequence number durably written.
    fn acknowledged(&self) -> Seq;
    /// Transactions handed over but not yet acknowledged.
    fn pending(&self) -> usize;
    /// Collect acknowledgements and errors from the writer (non-blocking).
    fn poll(&mut self) -> Vec<StoreError> {
        vec![]
    }
}

/// Everything kept in memory; acknowledged at once.
#[derive(Default)]
pub struct MemoryStore {
    pub log: Vec<Committed>,
}

impl Store for MemoryStore {
    fn append(&mut self, tx: Committed) -> Result<(), Refused> {
        self.log.push(tx);
        Ok(())
    }
    fn acknowledged(&self) -> Seq {
        self.log.last().map_or(Seq(0), |t| t.seq)
    }
    fn pending(&self) -> usize {
        0
    }
}
