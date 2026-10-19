//! The reasoning runtime in the game: job requests from committed changes go
//! to the scheduler; dispatch happens each frame within the budget (never
//! while paused); results are polled without blocking and handed to the
//! reducer as proposals at the next social boundary. Every outcome
//! (accepted, rejected and why, failed, late) is kept for the recording.

use std::sync::Arc;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::budget::{Finished, JobStatus};
use super::{Provider, Scheduler};
use crate::settlement::clock::RealClock;
use crate::settlement::context::{self, ContextBudget};
use crate::settlement::events::*;
use crate::settlement::ids::*;
use crate::settlement::persistence::Control;
use crate::settlement::plugin::{Settlement, SettlementChange, SettlementSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Requests go to the provider.
    Dispatch,
    /// Recorded results are replayed; nothing is dispatched.
    Replay,
    /// No reasoning at all (routines and rules only).
    Off,
}

/// What happened to one provider response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub job: JobId,
    pub actor: AgentId,
    /// The step the result was handed to the reducer after (or seen at).
    pub tick: u64,
    pub kind: String,
    pub detail: String,
}

#[derive(Resource)]
pub struct Reasoning {
    pub scheduler: Scheduler,
    pub provider: Box<dyn Provider>,
    pub clock: Arc<dyn RealClock>,
    pub budget: ContextBudget,
    pub mode: Mode,
    pub outcomes: Vec<Outcome>,
    /// Why the configured provider isn't available, if it isn't.
    pub unavailable: Option<String>,
    /// Outcomes already handed to the store, and the ledger last persisted.
    recorded: usize,
    ledger_saved: (u64, u64),
}

impl Reasoning {
    pub fn new(scheduler: Scheduler, provider: Box<dyn Provider>, clock: Arc<dyn RealClock>, mode: Mode) -> Self {
        Self { scheduler, provider, clock, budget: ContextBudget::default(), mode, outcomes: vec![], unavailable: None, recorded: 0, ledger_saved: (0, 0) }
    }
}

impl Reasoning {
    pub fn now(&self) -> u64 {
        self.clock.now_ms()
    }

    /// A one-line status for the HUD.
    pub fn status_line(&self) -> String {
        let now = self.now();
        let (_, n, tin, tout) = self.scheduler.window(now);
        let mode = match (&self.unavailable, self.mode) {
            (Some(why), _) => format!("UNAVAILABLE ({why}); routines and menus still work"),
            (None, Mode::Dispatch) => format!("{} ({})", self.provider.name(), self.provider.model()),
            (None, Mode::Replay) => "replay (no provider calls)".into(),
            (None, Mode::Off) => "off".into(),
        };
        let fault = if self.scheduler.ledger.fault.is_some() { "  BUDGET FAULT: dispatch blocked" } else { "" };
        let unusable = self.provider.unusable().map(|u| format!("  provider disabled: {u}")).unwrap_or_default();
        format!("Reasoning: {mode} | {} queued, {} thinking | last 60 s: {n}/{} calls, {tin} in / {tout} out tokens{fault}{unusable}", self.scheduler.queue_len(), self.scheduler.in_flight(), self.scheduler.config.total)
    }

    pub fn status_of(&self, job: JobId) -> Option<&JobStatus> {
        self.scheduler.statuses.get(&job)
    }
}

pub struct ReasoningPlugin;

impl Plugin for ReasoningPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, reason.after(SettlementSet::Drive).before(SettlementSet::Steer));
    }
}

fn reason(mut r: ResMut<Reasoning>, mut s: ResMut<Settlement>, mut changes: MessageReader<SettlementChange>) {
    let _cpu = crate::settlement::plugin::cpu_scope();
    reason_inner(&mut r, &mut s, &mut changes);
}

fn reason_inner(r: &mut ResMut<Reasoning>, s: &mut ResMut<Settlement>, changes: &mut MessageReader<SettlementChange>) {
    let r = &mut **r;
    let now = r.clock.now_ms();
    for SettlementChange(c) in changes.read() {
        match c {
            Change::Job(j) if r.mode == Mode::Dispatch => r.scheduler.enqueue(j.clone(), now),
            Change::Rejected { job: Some(j), reason, actor, .. } => {
                r.scheduler.note_rejected(*j, reason);
                r.outcomes.push(Outcome { job: *j, actor: *actor, tick: s.sim.tick, kind: "rejected".into(), detail: reason.clone() });
            }
            Change::Event(e) => {
                if let EventKind::Reasoned { job } = e.kind {
                    r.outcomes.push(Outcome { job, actor: e.actors[0], tick: s.sim.tick, kind: "accepted".into(), detail: e.outcome.clone() });
                }
            }
            _ => {}
        }
    }
    if r.mode != Mode::Dispatch || r.unavailable.is_some() {
        return;
    }
    let paused = s.paused || s.backpressure;
    let budget = r.budget.clone();
    let sim = &s.sim;
    r.scheduler.dispatch(now, r.provider.as_mut(), paused, &mut |job| {
        // Only jobs the reducer still wants.
        if !sim.jobs.contains_key(&job.id) {
            return Err(context::Decline::Stale("already settled".into()));
        }
        context::build(sim, job, &budget)
    });
    for f in r.scheduler.poll(now, r.provider.as_mut()) {
        match f {
            Finished::Proposal(p) => s.inbox.push_back(Input::Proposal(p)),
            Finished::Failed { job, actor, reason } => r.outcomes.push(Outcome { job, actor, tick: s.sim.tick, kind: "failed".into(), detail: reason }),
            Finished::Invalid { job, actor, reason, raw } => r.outcomes.push(Outcome { job, actor, tick: s.sim.tick, kind: "invalid".into(), detail: format!("{reason}: {raw}") }),
            Finished::Late { job, actor } => r.outcomes.push(Outcome { job, actor, tick: s.sim.tick, kind: "late".into(), detail: "arrived after its deadline; discarded".into() }),
        }
    }
    // Every outcome goes on the record; the spending ledger is persisted
    // whenever it changes (a dispatch or a settlement), so a restart can't reset it.
    for o in &r.outcomes[r.recorded..] {
        let _ = s.store.control(Control::Outcome { job: o.job.0, tick: o.tick, kind: o.kind.clone(), detail: o.detail.clone() });
    }
    r.recorded = r.outcomes.len();
    let mark = (r.scheduler.ledger.next_dispatch, r.scheduler.ledger.entries.iter().filter(|e| e.holds_slot()).count() as u64);
    if mark != r.ledger_saved {
        r.ledger_saved = mark;
        if let Ok(json) = serde_json::to_string(&r.scheduler.ledger.save(now, r.clock.wall_ms())) {
            let _ = s.store.control(Control::Budget { ledger: json });
        }
    }
}
