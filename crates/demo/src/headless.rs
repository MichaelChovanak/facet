//! Repeatable and windowless runs.
//!
//! - `--fixed HZ`: every frame advances the game by exactly 1/HZ s, however
//!   long the frame really took (`TimeUpdateStrategy::ManualDuration`), the
//!   terrain waits for the full-detail work it starts
//!   (`TerrainConfig::blocking`) and the schedules run on one thread in a
//!   set order. With the same flags and the same inputs (a `--bot`, a
//!   scripted strike), two runs then go the same way step for step.
//! - `--headless`: all of that (at `--fixed`'s rate, 60 by default) with no
//!   window and no renderer: the same plugins, systems and assets, stepped
//!   as fast as the machine goes. `--secs S` (60) is how many game seconds
//!   to run. It prints a line every 10 game seconds and a summary at the
//!   end with a `digest` of where everything ended up: two runs that went
//!   the same way print the same digest. `--profile` adds where the time
//!   went, by the engine's `profile` scopes.
//!
//! Made for `--survivors --bot --march --autopick`; the other games start
//! too, with nothing at the controls.

use std::time::{Duration, Instant};

use bevy::app::PluginGroupBuilder;
use bevy::ecs::schedule::SingleThreadedExecutor;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::WgpuSettings;
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use facet::FirstPerson;
use facet::stats::Health;
use facet::survivors::Run;

use crate::args::{arg, flag};

pub fn enabled() -> bool {
    flag("--headless")
}

/// The fixed step's rate, if steps are fixed: `--fixed HZ`, or 60 with
/// `--headless` alone.
pub fn fixed_hz() -> Option<f32> {
    arg::<f32>("--fixed").or(enabled().then_some(60.0)).filter(|hz| *hz > 0.0)
}

/// Bevy's plugins with no window, no event loop and no GPU. Meshes,
/// materials, cameras and UI nodes are still made (the game's systems
/// don't know the difference); nothing draws them.
pub fn plugins(assets: AssetPlugin) -> PluginGroupBuilder {
    DefaultPlugins
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .set(RenderPlugin { render_creation: WgpuSettings { backends: None, ..default() }.into(), ..default() })
        .set(assets)
        .disable::<WinitPlugin>()
}

/// Fixed steps, on one thread, in a set order (`--fixed`; call once every
/// plugin is added).
pub fn fix_steps(app: &mut App, hz: f32) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / hz as f64)));
    let mut schedules = app.world_mut().resource_mut::<Schedules>();
    for (_, schedule) in schedules.iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

/// Step the app `--secs` game seconds at `hz`, with no event loop.
pub fn run(mut app: App, hz: f32) {
    let secs = arg::<f32>("--secs").unwrap_or(60.0);
    let steps = (secs * hz).round() as u64;
    let every = (10.0 * hz) as u64;
    app.finish();
    app.cleanup();
    // --profile: where the time went (the engine's `profile` scopes).
    let profile = flag("--profile");
    if profile {
        facet::profile::enable();
    }
    let start = Instant::now();
    let mut done = 0;
    for step in 1..=steps {
        app.update();
        done = step;
        if profile {
            facet::profile::end_frame();
        }
        if app.should_exit().is_some() {
            break;
        }
        if step.is_multiple_of(every) && step < steps {
            println!("HEADLESS {:>5.0} s: {}", step as f32 / hz, state(app.world_mut()).0);
        }
    }
    let wall = start.elapsed().as_secs_f32();
    let game = done as f32 / hz;
    let (line, digest) = state(app.world_mut());
    println!("HEADLESS done: {done} steps at {hz} Hz = {game:.1} game s in {wall:.1} real s ({:.1}x real time)", game / wall.max(1e-6));
    println!("HEADLESS end: {line}");
    println!("HEADLESS digest: {digest:016x}");
    if profile {
        print!("{}", facet::profile::report(done as usize));
    }
}

/// Where things stand, in words, and a digest of it all (FNV-1a over the
/// player, the run and every creature's place and health, in a set order).
fn state(world: &mut World) -> (String, u64) {
    let mut bits: Vec<u32> = Vec::new();
    let mut line = String::new();
    let mut players = world.query::<(&FirstPerson, &Transform, Option<&Health>)>();
    for (fp, tf, health) in players.iter(world) {
        let at = tf.translation;
        bits.extend([at.x, at.y, at.z, fp.yaw, fp.pitch, health.map_or(0.0, |h| h.current)].map(f32::to_bits));
        line += &format!("player at ({:.1}, {:.1}, {:.1}), health {:.0}", at.x, at.y, at.z, health.map_or(0.0, |h| h.current));
    }
    // Everything else alive, by place (entity ids are not part of the
    // digest: they needn't match for two runs to have gone the same way).
    let mut others = world.query_filtered::<(&Transform, &Health), Without<FirstPerson>>();
    let mut alive: Vec<[u32; 4]> = others.iter(world).map(|(tf, h)| [tf.translation.x, tf.translation.y, tf.translation.z, h.current].map(f32::to_bits)).collect();
    alive.sort_unstable();
    line += &format!("; {} creatures", alive.len());
    bits.extend(alive.into_iter().flatten());
    if let Some(run) = world.get_resource::<Run>() {
        bits.extend([run.level, run.kills, run.xp.to_bits(), run.time.to_bits(), run.furthest.to_bits(), run.runs]);
        if run.offer.is_some() {
            line += "; cards up";
        }
        line += &format!("; run {}: level {}, {} kills, {:.0} m up the valley, {:.0} s", run.runs, run.level, run.kills, run.furthest, run.time);
    }
    if world.get_resource::<Time<Virtual>>().is_some_and(|t| t.is_paused()) {
        line += " (paused)";
    }
    let mut digest = 0xcbf2_9ce4_8422_2325u64;
    for b in bits.iter().flat_map(|b| b.to_le_bytes()) {
        digest = (digest ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    (line, digest)
}
