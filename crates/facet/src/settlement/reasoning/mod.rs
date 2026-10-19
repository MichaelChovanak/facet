//! Budgeted asynchronous reasoning.
//!
//! The reducer *requests* reasoning (`events::JobRequest`); the
//! [`Scheduler`] decides, on real time only, whether and when each job is
//! dispatched to a [`Provider`]; responses come back as proposals the
//! reducer validates (`proposals`). Routines, fleeing and combat never wait
//! on any of it, and the game works with zero inference budget.
//!
//! - `budget`: the rolling dispatch and token ledger, the queue, priorities,
//!   deadlines, retries, cancellation and telemetry.
//! - `mock`: the deterministic mock provider (it sees only the request
//!   text: the same context a live model would get) and a controllable
//!   slow / failing one for tests.
//! - `live`: an HTTP adapter for a configured endpoint and model.
//! - `replay`: recorded results, no provider calls.
//! - `runtime`: the Bevy resource and system tying it to the game.

use serde::{Deserialize, Serialize};

use super::ids::JobId;

pub mod budget;
pub mod live;
pub mod mock;
pub mod runtime;

#[cfg(test)]
mod tests;

pub use budget::{BudgetConfig, Scheduler};

/// One dispatch (a job's attempt).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DispatchId(pub u64);

/// What a provider is asked: the complete serialized request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderRequest {
    pub dispatch: DispatchId,
    pub job: JobId,
    pub attempt: u32,
    pub system: String,
    pub user: String,
    /// The output ceiling the provider must enforce (its API's max tokens).
    pub max_output: u32,
    /// What the scheduler reserved for the input.
    pub reserved_input: u32,
    pub seed: u64,
    /// Time left before the job's deadline (an HTTP call's own timeout).
    pub timeout_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u32,
    pub output: u32,
    /// Billable hidden reasoning, where the provider reports it.
    pub reasoning: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderError {
    /// Worth one retry (a background job, still useful).
    Transient(String),
    /// Not worth retrying.
    Permanent(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderResult {
    pub dispatch: DispatchId,
    pub job: JobId,
    pub result: Result<String, ProviderError>,
    /// Reported usage, if the provider reports it.
    pub usage: Option<Usage>,
    pub latency_ms: u64,
}

/// How a provider bills and counts, for deciding whether a configuration
/// can honour the caps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounting {
    /// It reports actual input/output usage per request.
    pub reports_usage: bool,
    /// Output is bounded by the API (max tokens).
    pub bounded_output: bool,
    /// It may bill hidden reasoning not bounded by the output cap.
    pub unbounded_hidden_reasoning: bool,
}

/// Every provider (mock, replay, live) behind one non-blocking interface.
pub trait Provider: Send + Sync {
    fn name(&self) -> String;
    fn model(&self) -> String;
    fn accounting(&self) -> Accounting;
    /// Begin a request; never blocks.
    fn start(&mut self, req: ProviderRequest);
    /// Finished requests (successes and failures), never blocking.
    fn poll(&mut self) -> Vec<ProviderResult>;
    /// Ask to stop a request. Billing may continue regardless.
    fn cancel(&mut self, dispatch: DispatchId);
    /// Why this configuration can't be used, if it can't.
    fn unusable(&self) -> Option<String> {
        let a = self.accounting();
        if !a.bounded_output {
            Some("output is not bounded by the provider API".into())
        } else if a.unbounded_hidden_reasoning {
            Some("the provider may bill hidden reasoning beyond the output cap".into())
        } else {
            None
        }
    }
}
