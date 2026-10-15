//! A tiny wall-clock profiler for benchmarks: `let _t = profile::scope("x");`
//! times the rest of the block. Off (one atomic load per scope) until
//! `enable`; `end_frame` closes a frame and `report` sums it all up.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Stats {
    /// This frame's time so far (s).
    frame: f64,
    /// Calls this frame.
    frame_calls: u64,
    total: f64,
    worst: f64,
    calls: u64,
}

static STATS: Mutex<Option<HashMap<&'static str, Stats>>> = Mutex::new(None);

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub struct Scope(Option<(&'static str, Instant)>);

pub fn scope(name: &'static str) -> Scope {
    Scope(ENABLED.load(Ordering::Relaxed).then(|| (name, Instant::now())))
}

impl Drop for Scope {
    fn drop(&mut self) {
        let Some((name, start)) = self.0 else { return };
        let dt = start.elapsed().as_secs_f64();
        let mut stats = STATS.lock().unwrap();
        let s = stats.get_or_insert_with(HashMap::new).entry(name).or_default();
        s.frame += dt;
        s.calls += 1;
        s.frame_calls += 1;
    }
}

static LAST: Mutex<String> = Mutex::new(String::new());

/// The scopes that took time in the last closed frame (ms), for logging spikes.
pub fn last_frame() -> String {
    LAST.lock().unwrap().clone()
}

/// Close the frame: fold each scope's frame time into its totals.
pub fn end_frame() {
    let mut stats = STATS.lock().unwrap();
    let mut last = String::new();
    for (name, s) in stats.get_or_insert_with(HashMap::new).iter() {
        if s.frame > 0.0005 || (s.frame_calls > 1 && name.ends_with('#')) {
            last += &format!("{name} {:.1} ({}), ", s.frame * 1e3, s.frame_calls);
        }
    }
    *LAST.lock().unwrap() = last;
    for s in stats.get_or_insert_with(HashMap::new).values_mut() {
        s.total += s.frame;
        s.worst = s.worst.max(s.frame);
        s.frame = 0.0;
        s.frame_calls = 0;
    }
}

/// One line per scope over `frames` frames, costliest first: average and
/// worst ms per frame, and calls.
pub fn report(frames: usize) -> String {
    let stats = STATS.lock().unwrap();
    let Some(stats) = stats.as_ref() else { return String::new() };
    let mut rows: Vec<_> = stats.iter().collect();
    rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
    rows.iter()
        .map(|(name, s)| format!("  {name:<22} avg {:6.2} ms/frame  worst {:7.2} ms  calls {}\n", s.total * 1e3 / frames.max(1) as f64, s.worst * 1e3, s.calls))
        .collect()
}
