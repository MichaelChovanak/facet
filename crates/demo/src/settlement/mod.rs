//! Settlement mode in the demo: the Ashgrove scenario, its scene and UI,
//! the headless benchmark, and the acceptance tests.
//!
//! `--settlement` selects it (the default demo is unchanged without it):
//!
//! - `--settlement-case accident|arson|false-accusation` (accident)
//! - `--seed N` (7)
//! - `--settlement-day-seconds S`: real seconds per simulated day (1200)
//! - `--settlement-provider mock|off`: reasoning provider (mock: the
//!   deterministic mock, answering after `--settlement-mock-latency MS`)

use std::sync::Arc;

use bevy::prelude::*;
use facet::settlement::clock::{RealClock, SystemClock};
use facet::settlement::context::ContextBudget;
use facet::settlement::plugin::{Settlement, SettlementPlugin};
use facet::settlement::reasoning::mock::MockProvider;
use facet::settlement::reasoning::runtime::{Mode, Reasoning, ReasoningPlugin};
use facet::settlement::reasoning::{BudgetConfig, Provider, Scheduler};
use facet::settlement::sim::{Sim, SimConfig};

pub mod check;
pub mod scenario;
pub mod scene;
pub mod script;
pub mod ui;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_knowledge;
#[cfg(test)]
mod tests_play;
#[cfg(test)]
mod tests_council;

pub use scenario::Case;

fn arg<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

/// Settlement options from the command line.
#[derive(Clone, Debug)]
pub struct Options {
    pub enabled: bool,
    pub case: Case,
    pub seed: u64,
    pub day_seconds: f32,
    /// mock (default), off, live, replay.
    pub provider: String,
    /// Real milliseconds the mock takes to answer.
    pub mock_latency_ms: u64,
}

impl Options {
    pub fn from_args() -> Self {
        let case = arg::<String>("--settlement-case").map(|c| Case::parse(&c).unwrap_or_else(|| panic!("--settlement-case: accident, arson or false-accusation, not {c}"))).unwrap_or(Case::Accident);
        Self {
            enabled: flag("--settlement"),
            case,
            seed: arg("--seed").unwrap_or(7),
            day_seconds: arg("--settlement-day-seconds").unwrap_or(1200.0),
            provider: arg("--settlement-provider").unwrap_or_else(|| "mock".into()),
            mock_latency_ms: arg("--settlement-mock-latency").unwrap_or(700),
        }
    }
}

/// The reasoning runtime for the chosen provider.
pub fn reasoning(o: &Options) -> Reasoning {
    let clock: Arc<dyn RealClock> = Arc::new(SystemClock::default());
    let (provider, mode): (Box<dyn Provider>, Mode) = match o.provider.as_str() {
        "mock" => (Box::new(MockProvider::new(clock.clone(), o.mock_latency_ms)), Mode::Dispatch),
        "off" => (Box::new(MockProvider::new(clock.clone(), 0)), Mode::Off),
        other => panic!("--settlement-provider: mock or off (live and replay come with persistence), not {other}"),
    };
    Reasoning { scheduler: Scheduler::new(BudgetConfig::default(), o.seed), provider, clock, budget: ContextBudget::default(), mode, outcomes: vec![] }
}

/// Is settlement mode selected?
pub fn enabled() -> bool {
    flag("--settlement")
}

pub fn config(o: &Options) -> SimConfig {
    SimConfig { day_seconds: o.day_seconds, ..SimConfig::default() }
}

/// Add settlement mode to the app (the world itself is set up by `main`).
pub fn install(app: &mut App, o: &Options) {
    let sim = Sim::new(&scenario::village(o.case, o.seed), config(o));
    app.insert_resource(Settlement::new(sim))
        .insert_resource(reasoning(o))
        .add_plugins((SettlementPlugin, ReasoningPlugin, ui::SettlementUiPlugin))
        .add_systems(PostStartup, scene::spawn_scene)
        .add_systems(Update, scene::show_aftermath);
    script::install(app);
    if let Some(secs) = arg::<f32>("--settlement-selfcheck") {
        app.insert_resource(check::SelfCheck { secs, stage: 0 }).add_systems(Last, check::self_check);
    }
}
