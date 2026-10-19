//! The second clock: real time, for reasoning budgets and network
//! deadlines. Simulation time (`ids::SimTime`) runs schedules and needs;
//! it can be paused or sped up. Budgets never read it: accelerating the
//! simulation never buys more inference.
//!
//! Every budget decision reads one injectable [`RealClock`], so tests can
//! step a [`ManualClock`] across rolling-window boundaries.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Real milliseconds on a monotonic clock (origin arbitrary per process).
pub trait RealClock: Send + Sync {
    fn now_ms(&self) -> u64;
    /// Wall-clock milliseconds since the Unix epoch, if known (saved with
    /// budget ledgers to judge elapsed time across restarts).
    fn wall_ms(&self) -> Option<u64>;
}

/// The process's monotonic clock.
pub struct SystemClock {
    start: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self { start: Instant::now() }
    }
}

/// The system clock starts here, so ages restored from a save never
/// saturate at zero.
pub const ORIGIN_MS: u64 = 1_000_000_000;

impl RealClock for SystemClock {
    fn now_ms(&self) -> u64 {
        ORIGIN_MS + self.start.elapsed().as_millis() as u64
    }
    fn wall_ms(&self) -> Option<u64> {
        SystemTime::now().duration_since(UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
    }
}

/// A clock tests move by hand. Clones share the same time.
#[derive(Clone, Default)]
pub struct ManualClock {
    ms: Arc<AtomicU64>,
    wall: Arc<AtomicU64>,
}

impl ManualClock {
    pub fn new(ms: u64) -> Self {
        let c = Self::default();
        c.set(ms);
        c
    }
    pub fn set(&self, ms: u64) {
        self.ms.store(ms, Ordering::SeqCst);
    }
    pub fn advance(&self, ms: u64) {
        self.ms.fetch_add(ms, Ordering::SeqCst);
    }
    pub fn set_wall(&self, ms: u64) {
        self.wall.store(ms, Ordering::SeqCst);
    }
}

impl RealClock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.ms.load(Ordering::SeqCst)
    }
    fn wall_ms(&self) -> Option<u64> {
        let w = self.wall.load(Ordering::SeqCst);
        (w > 0).then_some(w)
    }
}
