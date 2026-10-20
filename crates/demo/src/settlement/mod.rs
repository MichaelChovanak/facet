//! Settlement mode in the demo: the Ashgrove scenario, its scene and UI,
//! the headless benchmark, and the acceptance tests.
//!
//! `--settlement` selects it (the default demo is unchanged without it):
//!
//! - `--settlement-case accident|arson|false-accusation` (accident)
//! - `--seed N` (7)
//! - `--settlement-day-seconds S`: real seconds per simulated day (1200)
//! - `--settlement-provider mock|off|local|live|replay`: reasoning provider
//!   (mock: the deterministic mock, answering after
//!   `--settlement-mock-latency MS`; local: a model on a local Ollama
//!   server; live: the dialect `FACET_LLM_API` names, see `reasoning::live`)
//! - `--settlement-model NAME`: the model for local/live (else
//!   `FACET_LLM_MODEL`)
//! - `--settlement-fps N`: cap the frame rate (default 60 with a local
//!   model, so the game leaves it GPU time; 0 for uncapped)

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::prelude::*;
use facet::FirstPerson;
use facet::settlement::persistence::{FailAfter, read_budget, read_recording, read_save, replay, SqliteStore};
use facet::settlement::plugin::ReplayFeed;
use facet::settlement::reasoning::budget::{Ledger, SavedLedger};
use facet::settlement::reasoning::live::{Dialect, LiveConfig, LiveProvider};
use facet::settlement::clock::{RealClock, SystemClock};
use facet::settlement::plugin::{Settlement, SettlementPlugin};
use facet::settlement::reasoning::mock::MockProvider;
use facet::settlement::reasoning::runtime::{Mode, Reasoning, ReasoningPlugin};
use facet::settlement::reasoning::{BudgetConfig, Provider, Scheduler};
use facet::settlement::sim::{Sim, SimConfig};

pub mod bench;
pub mod check;
pub mod headless;
pub mod scenario;
pub mod scene;
pub mod script;
pub mod ui;

#[cfg(test)]
mod eval;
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
    /// The model for a local or live provider.
    pub model: Option<String>,
    /// Where sessions, saves and the spending ledger live.
    pub data: PathBuf,
    pub load: Option<PathBuf>,
    pub replay: Option<PathBuf>,
    /// Keep the session in memory only (no recording on disk).
    pub memory_only: bool,
    /// Frames per second to cap the window at (None: uncapped). A local
    /// model shares the GPU with the game; at the display's 165 Hz the
    /// game starved its generation (replies of 4-40 s instead of ~1 s).
    pub fps_cap: Option<f32>,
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
            model: arg("--settlement-model"),
            data: arg::<String>("--settlement-data").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/settlement"))),
            load: arg::<String>("--settlement-load").map(PathBuf::from),
            replay: arg::<String>("--settlement-replay").map(PathBuf::from),
            memory_only: flag("--settlement-memory"),
            fps_cap: match arg::<f32>("--settlement-fps") {
                Some(f) if f > 0.0 => Some(f),
                Some(_) => None,
                None => (arg::<String>("--settlement-provider").as_deref() == Some("local")).then_some(60.0),
            },
        }
    }
}

/// Is settlement mode selected?
pub fn enabled() -> bool {
    flag("--settlement")
}

pub fn config(o: &Options) -> SimConfig {
    SimConfig { day_seconds: o.day_seconds, ..SimConfig::default() }
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The most recent session recording in the data folder (for the budget
/// ledger left by the last run).
fn last_session(data: &Path) -> Option<PathBuf> {
    let dir = std::fs::read_dir(data.join("sessions")).ok()?;
    dir.filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x == "sqlite")).max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok()).map(|e| e.path())
}

/// The reasoning runtime for the chosen provider, its spending ledger
/// carried over (conservatively) from `ledger` if given.
pub fn reasoning(o: &Options, ledger: Option<SavedLedger>) -> Reasoning {
    let clock: Arc<dyn RealClock> = Arc::new(SystemClock::default());
    let mut unavailable = None;
    let mut bytes_per_token = None;
    let (provider, mode): (Box<dyn Provider>, Mode) = match o.provider.as_str() {
        "mock" => (Box::new(MockProvider::new(clock.clone(), o.mock_latency_ms)), Mode::Dispatch),
        "off" => (Box::new(MockProvider::new(clock.clone(), 0)), Mode::Off),
        "replay" => (Box::new(MockProvider::new(clock.clone(), 0)), Mode::Replay),
        "live" | "local" => match LiveConfig::from_env((o.provider == "local").then_some(Dialect::Ollama), o.model.clone()) {
            Ok(c) => {
                eprintln!("settlement: reasoning by {} via {} at {} (input estimated at {} bytes per token)", c.model, c.dialect.name(), c.endpoint, c.bytes_per_token);
                bytes_per_token = Some(c.bytes_per_token);
                let p = LiveProvider::new(c);
                p.preload();
                (Box::new(p), Mode::Dispatch)
            }
            Err(why) => {
                eprintln!("settlement: live provider unavailable: {why}");
                unavailable = Some(why);
                (Box::new(MockProvider::new(clock.clone(), 0)), Mode::Dispatch)
            }
        },
        other => panic!("--settlement-provider: mock, off, local, live or replay, not {other}"),
    };
    let mut scheduler = Scheduler::new(BudgetConfig::default(), o.seed);
    if let Some(saved) = ledger {
        scheduler.ledger = Ledger::restore(&saved, clock.now_ms(), clock.wall_ms(), scheduler.config.window_ms);
    }
    let mut r = Reasoning::new(scheduler, provider, clock, mode);
    r.unavailable = unavailable;
    if let Some(b) = bytes_per_token {
        r.budget.bytes_per_token = b;
    }
    r
}

/// Add settlement mode to the app (the world itself is set up by `main`).
/// Holds each frame to at least `frame` (sleeping at the end of it).
#[derive(Resource)]
struct FrameCap {
    frame: std::time::Duration,
    last: std::time::Instant,
}

fn cap_frames(mut c: ResMut<FrameCap>) {
    let spent = c.last.elapsed();
    if spent < c.frame {
        std::thread::sleep(c.frame - spent);
    }
    c.last = std::time::Instant::now();
}

pub fn install(app: &mut App, o: &Options) {
    if let Some(fps) = o.fps_cap {
        app.insert_resource(FrameCap { frame: std::time::Duration::from_secs_f32(1.0 / fps), last: std::time::Instant::now() });
        app.add_systems(Last, cap_frames);
    }
    // Where the world comes from: a recording to replay, a save, or new.
    let mut ledger = None;
    let mut feed = None;
    let sim = if let Some(path) = &o.replay {
        let rec = read_recording(path).unwrap_or_else(|e| {
            eprintln!("settlement: can't replay {}: {e}", path.display());
            std::process::exit(2)
        });
        let (_, report) = replay(&rec);
        println!("REPLAY CHECK {}: {} inputs, {} recorded reasoning results, {}/{} checkpoints matched, {} mismatches, provider calls {}, final state {}", path.display(), report.inputs, report.proposals, report.matched, report.checkpoints, report.mismatches.len(), report.provider_calls, report.final_hash);
        for m in report.mismatches.iter().take(5) {
            println!("  mismatch after transaction {}: recorded {} replayed {}", m.0, m.1, m.2);
        }
        feed = Some(ReplayFeed { txs: rec.txs.into_iter().collect(), checkpoints: rec.checkpoints, state_checkpoints: rec.state_checkpoints, transcript: 0, matched: 0, mismatches: vec![] });
        rec.initial
    } else if let Some(path) = &o.load {
        let save = read_save(path).unwrap_or_else(|e| {
            eprintln!("settlement: can't load {}: {e}", path.display());
            std::process::exit(2)
        });
        let mut sim = save.sim;
        let expired = sim.resume_after_load();
        println!("Loaded {} ({}, {}); {} unanswered reasoning jobs expired", path.display(), save.scenario, sim.now.label(), expired);
        ledger = Some(save.ledger);
        sim
    } else {
        Sim::new(&scenario::village(o.case, o.seed), config(o))
    };
    // The spending ledger also outlives runs without a save.
    if ledger.is_none() && o.replay.is_none() {
        ledger = last_session(&o.data).and_then(|p| read_budget(&p));
    }
    let mut settlement = Settlement::new(sim);
    if let Some(f) = feed {
        settlement.replay = Some(f);
    } else if !o.memory_only {
        let path = o.data.join("sessions").join(format!("session-{}-{}.sqlite", settlement.sim.scenario, wall_ms()));
        match SqliteStore::open(&path, 8192, vec![("scenario".into(), settlement.sim.scenario.clone()), ("seed".into(), settlement.sim.seed.to_string())], FailAfter(None)) {
            Ok(store) => {
                println!("Recording this session to {}", path.display());
                settlement.store = Box::new(store);
            }
            Err(e) => {
                eprintln!("settlement: no recording ({e}); continuing in memory");
                settlement.persistence_status = format!("NOT RECORDING: {e}");
            }
        }
        if let Err(e) = settlement.begin_session() {
            settlement.persistence_status = format!("NOT RECORDING: {e}");
        }
    }
    // --settlement-social off: the same bodies and scene, no social
    // processing (the benchmark's baseline).
    if arg::<String>("--settlement-social").as_deref() == Some("off") {
        settlement.social = false;
    }
    let r = reasoning(o, ledger);
    app.insert_resource(settlement)
        .insert_resource(r)
        .insert_resource(SaveDir(o.data.join("saves")))
        .add_plugins((SettlementPlugin, ReasoningPlugin, ui::SettlementUiPlugin))
        .add_systems(PostStartup, scene::spawn_scene)
        .add_systems(Update, (scene::show_aftermath, save_key, place_player_once));
    script::install(app);
    bench::install(app);
    if let Some(secs) = arg::<f32>("--settlement-selfcheck") {
        app.insert_resource(check::SelfCheck { secs, stage: 0 }).add_systems(Last, check::self_check);
    }
}

#[derive(Resource)]
pub struct SaveDir(pub PathBuf);

/// F5: save to a new file in the saves folder (never over an old one).
/// (`--settlement-save-at S`: also once, S real seconds in.)
fn save_key(time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, mut s: ResMut<Settlement>, r: Res<Reasoning>, dir: Res<SaveDir>, mut scripted_done: Local<bool>) {
    let scripted = !*scripted_done && arg::<f32>("--settlement-save-at").is_some_and(|t| time.elapsed_secs() >= t);
    if !(keys.just_pressed(KeyCode::F5) || scripted) || s.replay.is_some() {
        return;
    }
    *scripted_done |= scripted;
    let name = format!("{}-day{}-{}.facetsave", s.sim.scenario, s.sim.now.day(), wall_ms());
    let ledger = r.scheduler.ledger.save(r.now(), r.clock.wall_ms());
    if let Err(e) = s.request_save(dir.0.join(name), ledger, r.clock.wall_ms(), false) {
        s.persistence_status = format!("SAVE REFUSED: {e}");
    }
}

/// A loaded or replayed world starts with the player where they stood.
fn place_player_once(s: Res<Settlement>, mut players: Query<(&mut Transform, &FirstPerson)>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(me) = s.sim.player else { return };
    let Ok((mut tf, fp)) = players.single_mut() else { return };
    if !fp.placed {
        return;
    }
    *done = true;
    if s.sim.tick > 0 || s.replay.is_some() {
        let p = s.sim.agent(me).pos;
        if p != [0.0, 0.0] {
            tf.translation = Vec3::new(p[0], tf.translation.y, p[1]);
        }
    }
}
