//! Settlement mode in the demo: the Ashgrove scenario, its scene and UI,
//! the headless benchmark, and the acceptance tests.
//!
//! `--settlement` selects it (the default demo is unchanged without it):
//!
//! - `--settlement-case accident|arson|false-accusation` (accident)
//! - `--seed N` (7)
//! - `--settlement-day-seconds S`: real seconds per simulated day (1200)

use bevy::prelude::*;
use facet::settlement::plugin::{Settlement, SettlementPlugin};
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
}

impl Options {
    pub fn from_args() -> Self {
        let case = arg::<String>("--settlement-case").map(|c| Case::parse(&c).unwrap_or_else(|| panic!("--settlement-case: accident, arson or false-accusation, not {c}"))).unwrap_or(Case::Accident);
        Self { enabled: flag("--settlement"), case, seed: arg("--seed").unwrap_or(7), day_seconds: arg("--settlement-day-seconds").unwrap_or(1200.0) }
    }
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
        .add_plugins((SettlementPlugin, ui::SettlementUiPlugin))
        .add_systems(PostStartup, scene::spawn_scene)
        .add_systems(Update, scene::show_aftermath);
    script::install(app);
    if let Some(secs) = arg::<f32>("--settlement-selfcheck") {
        app.insert_resource(check::SelfCheck { secs, stage: 0 }).add_systems(Last, check::self_check);
    }
}
