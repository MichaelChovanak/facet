//! `--settlement-bench SECS`: the rendered 28-NPC scene, measured.
//!
//! The camera stands still at a fixed spot looking over the plaza and
//! market (the same in every run), the world loads, a warmup passes
//! (`--settlement-bench-warmup S`, 15), then for SECS seconds every frame's
//! time and its settlement work (social steps, steering, body sync,
//! reasoning, UI) are recorded. Run once as is and once with
//! `--settlement-social off` (same bodies and scene, no social processing)
//! for the baseline. `--settlement-bench-out FILE` writes JSON.

use bevy::prelude::*;
use facet::FirstPerson;
use facet::settlement::plugin::Settlement;
use facet::settlement::reasoning::runtime::Reasoning;
use serde_json::json;

use super::arg;

#[derive(Resource)]
pub struct Bench {
    secs: f32,
    warmup: f32,
    t: f32,
    frames: Vec<f32>,
    work: Vec<f32>,
    steps_at_start: u64,
}

pub fn install(app: &mut App) {
    if let Some(secs) = arg::<f32>("--settlement-bench") {
        app.insert_resource(Bench { secs, warmup: arg("--settlement-bench-warmup").unwrap_or(15.0), t: 0.0, frames: Vec::with_capacity(100_000), work: Vec::with_capacity(100_000), steps_at_start: 0 }).add_systems(Last, measure);
    }
}

fn pct(v: &[f32], q: f32) -> f32 {
    let mut v = v.to_vec();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * q).round() as usize]
}

fn measure(time: Res<Time>, mut b: ResMut<Bench>, s: Res<Settlement>, r: Res<Reasoning>, mut players: Query<(&mut Transform, &mut FirstPerson)>, mut exit: MessageWriter<AppExit>) {
    // The fixed view: on the plaza, looking down the market street.
    if let Ok((mut tf, mut fp)) = players.single_mut() {
        if fp.placed {
            tf.translation.x = -2.0;
            tf.translation.z = -24.0;
        }
        fp.yaw = 0.35;
        fp.pitch = -0.12;
    }
    let dt = time.delta_secs();
    b.t += dt;
    // Every settlement system's own time this frame (their scopes).
    let work = facet::settlement::plugin::take_frame_work_ms();
    if b.t < b.warmup {
        b.steps_at_start = s.telemetry.steps;
        return;
    }
    b.frames.push(dt * 1e3);
    b.work.push(work);
    if b.t < b.warmup + b.secs {
        return;
    }
    let f = &b.frames;
    let w = &b.work;
    let avg = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    let report = json!({
        "social": s.social,
        "seconds": b.secs,
        "warmup": b.warmup,
        "frames": f.len(),
        "frame_ms": {"avg": avg(f), "p50": pct(f, 0.5), "p95": pct(f, 0.95), "p99": pct(f, 0.99), "max": pct(f, 1.0)},
        "fps_avg": 1000.0 / avg(f),
        "settlement_work_ms": {"avg": avg(w), "p50": pct(w, 0.5), "p95": pct(w, 0.95), "p99": pct(w, 0.99), "max": pct(w, 1.0)},
        "frames_over_2ms_settlement": w.iter().filter(|x| **x > 2.0).count(),
        "slice_overruns": s.telemetry.overruns,
        "steps": s.telemetry.steps - b.steps_at_start,
        "owed_steps_at_end": s.telemetry.owed_steps,
        "sim_time_end": s.sim.now.label(),
        "journal": s.sim.journal.len(),
        "exposures": s.sim.metrics.exposures,
        "persistence_pending": s.store.pending(),
        "acknowledged_seq": s.store.acknowledged().0,
        "reasoning": r.status_line(),
        "reasoning_report": r.scheduler.report(r.now()),
    });
    println!("SETTLEMENT BENCH\n{}", serde_json::to_string_pretty(&report).unwrap());
    if let Some(out) = arg::<String>("--settlement-bench-out") {
        if let Some(dir) = std::path::Path::new(&out).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap());
    }
    exit.write(AppExit::Success);
}
