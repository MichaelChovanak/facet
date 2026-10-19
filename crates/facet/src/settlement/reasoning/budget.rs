//! The global reasoning budget, on real time only.
//!
//! - A rolling ledger of every dispatch (retries included): at most 6
//!   dialogue, 4 decision, 2 reflection and 12 in all per 60 s; at most
//!   24,000 input and 2,400 output tokens per 60 s, with 2,000 / 200 per
//!   dispatch. Input is reserved from the context's conservative estimate,
//!   output at its full ceiling, before dispatch; actual usage reconciles it
//!   when reported. An actual above the reservation is a budget fault that
//!   blocks dispatch until resolved.
//! - At most 2 requests in flight and at most 1 of them background, so a
//!   dialogue slot stays free. A queue of at most 128 jobs, coalesced by
//!   (person, kind, topic): a newer request supersedes the pending one.
//! - Priority within the caps: consequence, urgency, novelty and waiting
//!   time, a per-person cooldown and least-recently-served rotation among
//!   equals. Every decision's inputs are logged.
//! - Deadlines (15 s dialogue, 60 s background) from enqueueing; an
//!   expired turn is not retried; one retry for a transient background
//!   failure while still useful, counted as another dispatch. A timed-out
//!   request is abandoned but keeps its slot and its full reservation until
//!   the provider reports back or a conservative settlement time passes:
//!   cancelling never assumes billing stopped.
//!
//! Pause stops dispatch. Simulation speed never enters: all times here are
//! the injected `RealClock`'s.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::{DispatchId, Provider, ProviderError, ProviderRequest, Usage};
use crate::settlement::context::{BuiltContext, Decline};
use crate::settlement::events::*;
use crate::settlement::ids::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BudgetConfig {
    /// Dispatches per window: dialogue, decision, reflection.
    pub class_limits: [u32; 3],
    pub total: u32,
    pub window_ms: u64,
    pub max_input: u32,
    pub max_output: u32,
    pub window_input: u32,
    pub window_output: u32,
    pub max_in_flight: u32,
    pub max_background: u32,
    pub queue_cap: usize,
    pub dialogue_deadline_ms: u64,
    pub background_deadline_ms: u64,
    pub max_retries: u32,
    pub actor_cooldown_ms: u64,
    /// An abandoned request with unknown billing is settled at its full
    /// reservation (and its slot freed) after this long.
    pub settle_after_ms: u64,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            class_limits: [6, 4, 2],
            total: 12,
            window_ms: 60_000,
            max_input: 2_000,
            max_output: 200,
            window_input: 24_000,
            window_output: 2_400,
            max_in_flight: 2,
            max_background: 1,
            queue_cap: 128,
            dialogue_deadline_ms: 15_000,
            background_deadline_ms: 60_000,
            max_retries: 1,
            actor_cooldown_ms: 20_000,
            settle_after_ms: 120_000,
        }
    }
}

pub fn class(kind: JobKind) -> usize {
    match kind {
        JobKind::Dialogue => 0,
        JobKind::Decision => 1,
        JobKind::Reflection => 2,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryState {
    InFlight,
    Done,
    Failed,
    /// Timed out or cancelled; billing unknown; still holds its slot.
    Abandoned,
    /// Settled at the full reservation (billing never confirmed).
    Settled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub dispatch: DispatchId,
    pub job: JobId,
    pub actor: AgentId,
    pub kind: JobKind,
    pub attempt: u32,
    pub at_ms: u64,
    pub reserved_in: u32,
    pub reserved_out: u32,
    pub actual: Option<Usage>,
    pub state: EntryState,
}

impl LedgerEntry {
    /// Tokens charged: the actual, once known; the reservation otherwise.
    pub fn charged(&self) -> (u32, u32) {
        match (self.state, self.actual) {
            (EntryState::Done | EntryState::Failed, Some(u)) => (u.input, u.output + u.reasoning),
            _ => (self.reserved_in, self.reserved_out),
        }
    }
    pub fn holds_slot(&self) -> bool {
        matches!(self.state, EntryState::InFlight | EntryState::Abandoned)
    }
}

/// The dispatch ledger: what persists across saves and restarts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    pub entries: VecDeque<LedgerEntry>,
    pub next_dispatch: u64,
    /// A reported accounting fault; dispatch is blocked while set.
    pub fault: Option<String>,
}

/// A ledger as saved: entry ages instead of clock readings (the monotonic
/// clock restarts with the process).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLedger {
    pub entries: Vec<(u64, LedgerEntry)>,
    pub next_dispatch: u64,
    pub fault: Option<String>,
    /// Wall clock at saving (ms since the epoch), if known.
    pub wall_ms: Option<u64>,
}

impl Ledger {
    pub fn in_window<'a>(&'a self, now: u64, window: u64) -> impl Iterator<Item = &'a LedgerEntry> + 'a {
        self.entries.iter().filter(move |e| e.at_ms + window > now && e.at_ms <= now)
    }

    pub fn save(&self, now: u64, wall_ms: Option<u64>) -> SavedLedger {
        SavedLedger { entries: self.entries.iter().map(|e| (now.saturating_sub(e.at_ms), e.clone())).collect(), next_dispatch: self.next_dispatch, fault: self.fault.clone(), wall_ms }
    }

    /// Restore conservatively: entries age by the wall-clock time that
    /// passed only if the wall clock is known and moved forward; otherwise
    /// they count as if dispatched just now (a full cooldown). Requests in
    /// flight at saving have unknown billing: settled at their reservation.
    pub fn restore(saved: &SavedLedger, now: u64, wall_now: Option<u64>, window_ms: u64) -> Ledger {
        let elapsed = match (saved.wall_ms, wall_now) {
            (Some(then), Some(w)) if w >= then => Some(w - then),
            _ => None,
        };
        let entries = saved
            .entries
            .iter()
            // Entries that have aged out of every window no longer limit anything.
            .filter(|(age, _)| elapsed.is_none_or(|dt| age + dt < window_ms))
            .map(|(age, e)| {
                let mut e = e.clone();
                let age = match elapsed {
                    Some(dt) => age + dt,
                    None => 0,
                };
                e.at_ms = now.saturating_sub(age);
                if e.holds_slot() {
                    e.state = EntryState::Settled;
                }
                e
            })
            .collect();
        Ledger { entries, next_dispatch: saved.next_dispatch, fault: saved.fault.clone() }
    }
}

/// What the UI shows for a job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JobStatus {
    Queued,
    Thinking,
    Done,
    Failed(String),
    Expired,
    Superseded,
    Dropped,
    Declined(String),
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Pending {
    job: JobRequest,
    enqueued_ms: u64,
    deadline_ms: u64,
    attempt: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Flight {
    job: JobRequest,
    context: BuiltContext,
    attempt: u32,
    started_ms: u64,
    deadline_ms: u64,
    abandoned: bool,
    enqueued_ms: u64,
}

/// One logged dispatch decision with its priority inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub at_ms: u64,
    pub job: JobId,
    pub actor: AgentId,
    pub kind: JobKind,
    pub priority: f32,
    pub consequence: f32,
    pub urgency: f32,
    pub novelty: f32,
    pub waited_ms: u64,
    pub reserved_in: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BudgetTelemetry {
    pub enqueued: u64,
    pub dispatched: [u64; 3],
    pub retries: u64,
    pub timeouts: u64,
    pub settled: u64,
    pub failed: u64,
    pub completed: u64,
    pub late: u64,
    pub invalid: u64,
    pub rejected: u64,
    pub superseded: u64,
    pub dropped: u64,
    pub expired_queued: u64,
    pub declined: u64,
    /// Background jobs that expired while waiting.
    pub background_starved: u64,
    pub reserved_in: u64,
    pub reserved_out: u64,
    pub actual_in: u64,
    pub actual_out: u64,
    /// The tightest single call: the highest provider-counted input as a
    /// share of what was reserved for it (above 1.0 is a budget fault).
    #[serde(default)]
    pub peak_input_share: f32,
    pub latencies_ms: Vec<u64>,
    pub per_actor: BTreeMap<AgentId, u32>,
    pub decisions: VecDeque<Decision>,
    pub max_queue: usize,
}

/// A finished dispatch, for the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Finished {
    /// Parsed on time: give it to the reducer to validate.
    Proposal(Box<ProposalIn>),
    /// The provider failed (after any retry).
    Failed { job: JobId, actor: AgentId, reason: String },
    /// Not a valid response object.
    Invalid { job: JobId, actor: AgentId, reason: String, raw: String },
    /// Arrived after its deadline: discarded (usage still reconciled).
    Late { job: JobId, actor: AgentId },
}

pub struct Scheduler {
    pub config: BudgetConfig,
    pub ledger: Ledger,
    queue: Vec<Pending>,
    flights: BTreeMap<DispatchId, Flight>,
    last_served: BTreeMap<AgentId, u64>,
    pub telemetry: BudgetTelemetry,
    pub statuses: BTreeMap<JobId, JobStatus>,
    pub seed: u64,
}

impl Scheduler {
    pub fn new(config: BudgetConfig, seed: u64) -> Self {
        Self { config, ledger: Ledger::default(), queue: Vec::new(), flights: BTreeMap::new(), last_served: BTreeMap::new(), telemetry: BudgetTelemetry::default(), statuses: BTreeMap::new(), seed }
    }

    /// How long the oldest queued job has waited (ms).
    pub fn oldest_queued_ms(&self, now: u64) -> u64 {
        self.queue.iter().map(|p| now.saturating_sub(p.enqueued_ms)).max().unwrap_or(0)
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn in_flight(&self) -> usize {
        self.ledger.entries.iter().filter(|e| e.holds_slot()).count()
    }

    fn background_in_flight(&self) -> usize {
        self.ledger.entries.iter().filter(|e| e.holds_slot() && e.kind.background()).count()
    }

    fn deadline(&self, kind: JobKind) -> u64 {
        if kind == JobKind::Dialogue { self.config.dialogue_deadline_ms } else { self.config.background_deadline_ms }
    }

    fn priority(&self, p: &Pending, now: u64) -> f32 {
        let waited = now.saturating_sub(p.enqueued_ms) as f32 / 60_000.0;
        p.job.consequence + 0.7 * p.job.urgency + 0.4 * p.job.novelty + 0.5 * waited.min(1.0)
    }

    /// Queue a job (coalescing by person, kind and topic).
    pub fn enqueue(&mut self, job: JobRequest, now: u64) {
        self.telemetry.enqueued += 1;
        if let Some(i) = self.queue.iter().position(|p| p.job.actor == job.actor && p.job.kind == job.kind && p.job.topic == job.topic) {
            let old = self.queue.remove(i);
            self.statuses.insert(old.job.id, JobStatus::Superseded);
            self.telemetry.superseded += 1;
        }
        let deadline = now + self.deadline(job.kind);
        self.statuses.insert(job.id, JobStatus::Queued);
        self.queue.push(Pending { job, enqueued_ms: now, deadline_ms: deadline, attempt: 0 });
        if self.queue.len() > self.config.queue_cap {
            // Drop the lowest priority (possibly the newcomer).
            let (i, _) = self.queue.iter().enumerate().min_by(|a, b| self.priority(a.1, now).total_cmp(&self.priority(b.1, now)).then(b.1.job.id.cmp(&a.1.job.id))).unwrap();
            let gone = self.queue.remove(i);
            self.statuses.insert(gone.job.id, JobStatus::Dropped);
            self.telemetry.dropped += 1;
        }
        self.telemetry.max_queue = self.telemetry.max_queue.max(self.queue.len());
    }

    /// Forget a job the reducer resolved some other way.
    pub fn forget(&mut self, job: JobId) {
        self.queue.retain(|p| p.job.id != job);
    }

    /// Dispatches and tokens used in the window ending now.
    pub fn window(&self, now: u64) -> ([u32; 3], u32, u32, u32) {
        let mut by = [0u32; 3];
        let (mut n, mut tin, mut tout) = (0, 0, 0);
        for e in self.ledger.in_window(now, self.config.window_ms) {
            by[class(e.kind)] += 1;
            n += 1;
            let (i, o) = e.charged();
            tin += i;
            tout += o;
        }
        (by, n, tin, tout)
    }

    /// Dispatch whatever the caps allow, best first. `build` makes the
    /// context for a job at the moment of dispatch (or declines it).
    pub fn dispatch(&mut self, now: u64, provider: &mut dyn Provider, paused: bool, build: &mut dyn FnMut(&JobRequest) -> Result<BuiltContext, Decline>) {
        // Expired while queued: dropped, never retried.
        let (expired, keep): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut self.queue).into_iter().partition(|p| now > p.deadline_ms);
        self.queue = keep;
        for p in expired {
            self.statuses.insert(p.job.id, JobStatus::Expired);
            self.telemetry.expired_queued += 1;
            if p.job.kind.background() {
                self.telemetry.background_starved += 1;
            }
        }
        if paused || self.ledger.fault.is_some() || provider.unusable().is_some() {
            return;
        }
        loop {
            if self.in_flight() >= self.config.max_in_flight as usize {
                break;
            }
            let (by, total, tin, tout) = self.window(now);
            if total >= self.config.total || tout + self.config.max_output > self.config.window_output {
                break;
            }
            let background_ok = self.background_in_flight() < self.config.max_background as usize;
            // Rank: priority, then least recently served, then oldest job.
            let mut order: Vec<(f32, u64, JobId, usize)> = self
                .queue
                .iter()
                .enumerate()
                .filter(|(_, p)| by[class(p.job.kind)] < self.config.class_limits[class(p.job.kind)])
                .filter(|(_, p)| background_ok || !p.job.kind.background())
                .map(|(i, p)| (self.priority(p, now), self.last_served.get(&p.job.actor).copied().unwrap_or(0), p.job.id, i))
                .collect();
            if order.is_empty() {
                break;
            }
            // Similar ranks (within 0.1) rotate: least recently served first.
            order.sort_by(|a, b| ((b.0 * 10.0).round()).total_cmp(&((a.0 * 10.0).round())).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            // Per-person cooldown, unless nobody else is waiting.
            let cool = |s: &Self, i: usize| s.last_served.get(&s.queue[i].job.actor).is_some_and(|t| now < t + s.config.actor_cooldown_ms);
            let pick = order.iter().find(|o| !cool(self, o.3)).or(order.first()).map(|o| o.3).unwrap();
            let p = self.queue.remove(pick);
            let ctx = match build(&p.job) {
                Ok(c) => c,
                Err(d) => {
                    self.statuses.insert(p.job.id, JobStatus::Declined(format!("{d:?}")));
                    self.telemetry.declined += 1;
                    continue;
                }
            };
            if ctx.estimate > self.config.max_input {
                self.statuses.insert(p.job.id, JobStatus::Declined(format!("input {} over the {} ceiling", ctx.estimate, self.config.max_input)));
                self.telemetry.declined += 1;
                continue;
            }
            if tin + ctx.estimate > self.config.window_input {
                // Not now: put it back and stop for this round.
                self.queue.insert(pick.min(self.queue.len()), p);
                break;
            }
            self.ledger.next_dispatch += 1;
            let dispatch = DispatchId(self.ledger.next_dispatch);
            let entry = LedgerEntry { dispatch, job: p.job.id, actor: p.job.actor, kind: p.job.kind, attempt: p.attempt, at_ms: now, reserved_in: ctx.estimate, reserved_out: self.config.max_output, actual: None, state: EntryState::InFlight };
            self.ledger.entries.push_back(entry);
            self.telemetry.dispatched[class(p.job.kind)] += 1;
            self.telemetry.reserved_in += ctx.estimate as u64;
            self.telemetry.reserved_out += self.config.max_output as u64;
            *self.telemetry.per_actor.entry(p.job.actor).or_default() += 1;
            self.telemetry.decisions.push_back(Decision {
                at_ms: now,
                job: p.job.id,
                actor: p.job.actor,
                kind: p.job.kind,
                priority: self.priority(&p, now),
                consequence: p.job.consequence,
                urgency: p.job.urgency,
                novelty: p.job.novelty,
                waited_ms: now.saturating_sub(p.enqueued_ms),
                reserved_in: ctx.estimate,
            });
            if self.telemetry.decisions.len() > 64 {
                self.telemetry.decisions.pop_front();
            }
            self.last_served.insert(p.job.actor, now);
            self.statuses.insert(p.job.id, JobStatus::Thinking);
            let seed = fnv64(format!("{}:{}:{}", self.seed, p.job.id.0, p.attempt).as_bytes());
            provider.start(ProviderRequest { dispatch, job: p.job.id, attempt: p.attempt, system: ctx.system.clone(), user: ctx.user.clone(), max_output: self.config.max_output, reserved_input: ctx.estimate, seed, timeout_ms: p.deadline_ms.saturating_sub(now) });
            self.flights.insert(dispatch, Flight { job: p.job, context: ctx, attempt: p.attempt, started_ms: now, deadline_ms: p.deadline_ms, abandoned: false, enqueued_ms: p.enqueued_ms });
        }
        // Drop very old ledger entries (outside any window and settled).
        while self.ledger.entries.front().is_some_and(|e| !e.holds_slot() && e.at_ms + self.config.window_ms * 2 < now) {
            self.ledger.entries.pop_front();
        }
    }

    fn entry(&mut self, d: DispatchId) -> Option<&mut LedgerEntry> {
        self.ledger.entries.iter_mut().find(|e| e.dispatch == d)
    }

    /// Collect results, enforce deadlines and settlements.
    pub fn poll(&mut self, now: u64, provider: &mut dyn Provider) -> Vec<Finished> {
        let mut out = Vec::new();
        for r in provider.poll() {
            let Some(f) = self.flights.remove(&r.dispatch) else { continue };
            let reserved = self.entry(r.dispatch).map(|e| (e.reserved_in, e.reserved_out)).unwrap_or((0, 0));
            if let Some(u) = r.usage {
                self.telemetry.actual_in += u.input as u64;
                self.telemetry.actual_out += (u.output + u.reasoning) as u64;
                if reserved.0 > 0 {
                    self.telemetry.peak_input_share = self.telemetry.peak_input_share.max(u.input as f32 / reserved.0 as f32);
                }
                if u.input > reserved.0 {
                    self.ledger.fault = Some(format!("input underestimated: reserved {} tokens, the provider counted {} ({})", reserved.0, u.input, f.job.id));
                } else if u.output + u.reasoning > reserved.1 {
                    self.ledger.fault = Some(format!("output over its reservation: {} > {} ({})", u.output + u.reasoning, reserved.1, f.job.id));
                }
            }
            let ok = r.result.is_ok();
            if let Some(e) = self.entry(r.dispatch) {
                e.actual = r.usage;
                // Without reported usage, the reservation stands (settled).
                e.state = match (ok, r.usage.is_some()) {
                    (true, true) => EntryState::Done,
                    (false, true) => EntryState::Failed,
                    _ => EntryState::Settled,
                };
            }
            self.telemetry.latencies_ms.push(r.latency_ms);
            if f.abandoned {
                self.telemetry.late += 1;
                out.push(Finished::Late { job: f.job.id, actor: f.job.actor });
                continue;
            }
            match r.result {
                Ok(text) => {
                    self.telemetry.completed += 1;
                    match parse_response(&text) {
                        Ok(response) => {
                            self.statuses.insert(f.job.id, JobStatus::Done);
                            out.push(Finished::Proposal(Box::new(ProposalIn {
                                job: f.job.id,
                                actor: f.job.actor,
                                kind: f.job.kind,
                                topic: f.job.topic,
                                versions: f.context.versions.clone(),
                                allowed: f.context.allowed.clone(),
                                response,
                                provider: provider.name(),
                                model: provider.model(),
                                input_hash: f.context.hash,
                            })));
                        }
                        Err(reason) => {
                            self.telemetry.invalid += 1;
                            self.statuses.insert(f.job.id, JobStatus::Rejected(reason.clone()));
                            out.push(Finished::Invalid { job: f.job.id, actor: f.job.actor, reason, raw: text });
                        }
                    }
                }
                Err(ProviderError::Transient(why)) if f.job.kind.background() && f.attempt < self.config.max_retries && now < f.deadline_ms => {
                    // One retry, counted as another dispatch when it goes.
                    self.telemetry.retries += 1;
                    self.statuses.insert(f.job.id, JobStatus::Queued);
                    let _ = why;
                    self.queue.push(Pending { job: f.job, enqueued_ms: f.enqueued_ms, deadline_ms: f.deadline_ms, attempt: f.attempt + 1 });
                }
                Err(e) => {
                    self.telemetry.failed += 1;
                    let reason = match e {
                        ProviderError::Transient(s) | ProviderError::Permanent(s) => s,
                    };
                    self.statuses.insert(f.job.id, JobStatus::Failed(reason.clone()));
                    out.push(Finished::Failed { job: f.job.id, actor: f.job.actor, reason });
                }
            }
        }
        // Deadlines: abandon (keep slot and reservation; billing unknown).
        let late: Vec<DispatchId> = self.flights.iter().filter(|(_, f)| !f.abandoned && now > f.deadline_ms).map(|(d, _)| *d).collect();
        for d in late {
            provider.cancel(d);
            let f = self.flights.get_mut(&d).unwrap();
            f.abandoned = true;
            let job = f.job.id;
            self.telemetry.timeouts += 1;
            self.statuses.insert(job, JobStatus::Expired);
            if let Some(e) = self.entry(d) {
                e.state = EntryState::Abandoned;
            }
        }
        // Settlement: never heard back; charge everything, free the slot.
        let settle: Vec<DispatchId> = self.flights.iter().filter(|(_, f)| f.abandoned && now > f.started_ms + self.config.settle_after_ms).map(|(d, _)| *d).collect();
        for d in settle {
            self.flights.remove(&d);
            self.telemetry.settled += 1;
            if let Some(e) = self.entry(d) {
                e.state = EntryState::Settled;
            }
        }
        out
    }

    /// The reducer refused a proposal.
    pub fn note_rejected(&mut self, job: JobId, reason: &str) {
        self.telemetry.rejected += 1;
        self.statuses.insert(job, JobStatus::Rejected(reason.to_string()));
    }

    /// Clear a budget fault after correcting the estimate (operator action).
    pub fn resolve_fault(&mut self) -> Option<String> {
        self.ledger.fault.take()
    }

    /// Latency percentile (ms) over completed requests.
    pub fn latency(&self, q: f32) -> Option<u64> {
        let mut v = self.telemetry.latencies_ms.clone();
        if v.is_empty() {
            return None;
        }
        v.sort();
        Some(v[((v.len() - 1) as f32 * q).round() as usize])
    }

    /// Plain-text telemetry for the inspector.
    pub fn report(&self, now: u64) -> String {
        let (by, n, tin, tout) = self.window(now);
        let t = &self.telemetry;
        let oldest = self.queue.iter().map(|p| now.saturating_sub(p.enqueued_ms)).max().unwrap_or(0);
        let mut s = format!(
            "Window (last 60 s): {n}/{} dispatches (dialogue {}/{}, decision {}/{}, reflection {}/{}); tokens in {tin}/{} out {tout}/{}\n",
            self.config.total, by[0], self.config.class_limits[0], by[1], self.config.class_limits[1], by[2], self.config.class_limits[2], self.config.window_input, self.config.window_output
        );
        s += &format!("In flight {}/{} (background {}/{}); queue {} (max {}, oldest {:.1} s)\n", self.in_flight(), self.config.max_in_flight, self.background_in_flight(), self.config.max_background, self.queue.len(), t.max_queue, oldest as f32 / 1000.0);
        s += &format!("Totals: dispatched {:?} (retries {}), completed {}, failed {}, timeouts {}, settled {}, late {}, invalid {}, rejected by validation {}, superseded {}, dropped {}, expired in queue {} (background starved {}), declined {}\n", t.dispatched, t.retries, t.completed, t.failed, t.timeouts, t.settled, t.late, t.invalid, t.rejected, t.superseded, t.dropped, t.expired_queued, t.background_starved, t.declined);
        s += &format!("Tokens: reserved in {} out {}; actual in {} out {}\n", t.reserved_in, t.reserved_out, t.actual_in, t.actual_out);
        s += &format!("Latency p50 {:?} p95 {:?} p99 {:?} ms\n", self.latency(0.5), self.latency(0.95), self.latency(0.99));
        if let Some(f) = &self.ledger.fault {
            s += &format!("BUDGET FAULT (dispatch blocked): {f}\n");
        }
        let per: Vec<String> = t.per_actor.iter().map(|(a, n)| format!("{a}:{n}")).collect();
        s += &format!("Per person: {}\n", per.join(" "));
        for d in t.decisions.iter().rev().take(5) {
            s += &format!("  dispatched {} {} {:?} prio {:.2} (c {:.1} u {:.1} n {:.1} waited {} ms) in {}\n", d.job, d.actor, d.kind, d.priority, d.consequence, d.urgency, d.novelty, d.waited_ms, d.reserved_in);
        }
        s
    }
}

/// Parse a model's reply into the response contract (the first JSON
/// object in the text). Schema only; meaning is the reducer's to check.
///
/// Field by field: a part that can't be read (an action with a quantity
/// written as text, a memory without its text) is left out and noted in
/// `unparsed` instead of losing the whole reply. Repeated keys keep the
/// last value. Only text that holds no JSON object at all is refused.
pub fn parse_response(text: &str) -> Result<Response, String> {
    use serde_json::Value;
    let start = text.find('{').ok_or("no JSON object")?;
    let end = text.rfind('}').ok_or("no JSON object")?;
    if end < start {
        return Err("no JSON object".into());
    }
    let v: Value = serde_json::from_str(&text[start..=end]).map_err(|e| format!("not JSON: {e}"))?;
    let obj = v.as_object().ok_or("not a JSON object")?;
    let mut r = Response::default();
    match obj.get("speech") {
        None | Some(Value::Null) => {}
        Some(Value::String(t)) if t.trim().is_empty() => {}
        Some(Value::String(t)) => r.speech = Some(t.clone()),
        Some(_) => r.unparsed.push("speech that wasn't text".into()),
    }
    match obj.get("action") {
        None | Some(Value::Null) => {}
        Some(Value::String(t)) if t.eq_ignore_ascii_case("none") || t.is_empty() => {}
        Some(a) => match serde_json::from_value::<ProposedAction>(a.clone()).or_else(|_| serde_json::from_value::<ProposedAction>(coerce(a))) {
            Ok(a) => r.action = Some(a),
            Err(e) => r.unparsed.push(format!("action ({e})")),
        },
    }
    if let Some(Value::Array(cites)) = obj.get("cites") {
        r.cites = cites.iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
    }
    if let Some(Value::Array(memory)) = obj.get("memory") {
        for m in memory {
            match serde_json::from_value::<MemoryProposal>(m.clone()) {
                Ok(m) => r.memory.push(m),
                Err(e) => r.unparsed.push(format!("a memory ({e})")),
            }
        }
    }
    Ok(r)
}

/// Common slips in an action's fields: "true"/"false" and numbers written
/// as text. (Ranges like "1-6" stay unreadable: that's a choice not made.)
fn coerce(a: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    let mut a = a.clone();
    if let Some(o) = a.as_object_mut() {
        for (k, v) in o.iter_mut() {
            if k == "kind" {
                continue;
            }
            if let Some(t) = v.as_str() {
                let t = t.trim();
                if t == "true" || t == "false" {
                    *v = Value::Bool(t == "true");
                } else if let Ok(n) = t.parse::<i64>() {
                    *v = Value::from(n);
                }
            }
        }
    }
    a
}
