//! The World history (epochs R1 to R7): Landform, then the Shaping, then
//! the Present. (The Greening and the Wilding come with later slices.)
//!
//! - [`shape`] runs rain, runoff, erosion, deposition, slumping and channel carving at
//!   `shaping_step` Years per Step until the mean height change stays under
//!   `shaping_settle` over `settle_window` Steps (Settled) or
//!   `shaping_years_max` runs out (epochs R3, edge cases).
//!   Rain doesn't change with the Seasons (ground Open: fallback), so one
//!   Season of water per Step, times four, is the Step's yearly Flow.
//! - [`Present`] steps one Season at a time with the ground heights frozen:
//!   water soaks in, runs and dries; once a Year the Flow, Rivers, Lakes and
//!   Moisture are updated and soil builds from Litter (Ground R14). Nothing
//!   erodes (D10).
//!   Flora (when there is any) steps once a Year after the Season that ends
//!   it (flora R23, decisions O29): the caller runs `Flora::year` then.
//! - The Greening is in `greening`.
//! - [`world`] runs the history for a seed, reusing a Shaping Snapshot whose
//!   key matches (epochs R4, see `snapshot`).

use std::path::Path;
use std::time::Instant;

use crate::erosion;
use crate::ground::Ground;
use crate::landform::{Surface, landform};
use crate::light;
use crate::snapshot;
use crate::soil;
use crate::tuning::Tuning;
use crate::water::{self, Routing};

/// The five Epochs, in order (epochs R1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Epoch {
    Landform,
    Shaping,
    Greening,
    Wilding,
    Present,
}

impl Epoch {
    pub fn name(self) -> &'static str {
        match self {
            Epoch::Landform => "Landform",
            Epoch::Shaping => "Shaping",
            Epoch::Greening => "Greening",
            Epoch::Wilding => "Wilding",
            Epoch::Present => "Present",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Epoch::Landform, Epoch::Shaping, Epoch::Greening, Epoch::Wilding, Epoch::Present].into_iter().find(|e| e.name().eq_ignore_ascii_case(s))
    }
}

/// How the Shaping went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapingReport {
    pub steps: u32,
    pub years: f32,
    pub settled: bool,
    /// Mean height change of each Step (m per century).
    pub rates: Vec<f32>,
    /// Mean net height change over each `settle_window` (m per century):
    /// the Settled measure.
    pub window_rates: Vec<f32>,
    /// Wall time it took (s), as first run (a Snapshot keeps it).
    pub seconds: f32,
}

/// Where the terrain comes from: a name (part of the Snapshot key, so a
/// different generator never reuses another's Shaping) and its function.
pub struct Source<'a> {
    pub name: &'a str,
    pub terrain: &'a (dyn Fn(f32, f32) -> (f32, Surface) + Sync),
}

/// One Year of water on the current heights, to fill Flow, Rivers, Lakes
/// and soil water (used after the Landform and the Shaping).
pub fn settle_water(g: &mut Ground, tuning: &Tuning, r: &Routing) {
    let mut out = Vec::new();
    // Two Years: the first wets the soil, the second is the steady one.
    for _ in 0..2 {
        let mut year = vec![0.0f32; g.len()];
        for _ in 0..4 {
            water::season(g, r, tuning, 0.25, &mut out);
            for (y, o) in year.iter_mut().zip(&out) {
                *y += o;
            }
        }
        g.flow = year;
    }
    water::classify(g, r, tuning);
}

/// Mean |a - b| over all Columns (m).
fn mean_change(a: &[f32], b: &[f32]) -> f32 {
    let sum: f64 = a.iter().zip(b).map(|(a, b)| (a - b).abs() as f64).sum();
    (sum / a.len().max(1) as f64) as f32
}

/// Light, Warmth and Moisture for the current heights and water.
pub fn derive(g: &mut Ground, tuning: &Tuning, seed: u32) {
    light::warmth(g, tuning, seed);
    light::light(g, tuning);
    water::moisture(g, tuning);
}

/// Run the Shaping on `g`. `on_step(g, step, rate)` is called after every
/// Step (for progress lines and timelapse frames).
pub fn shape(g: &mut Ground, tuning: &Tuning, seed: u32, mut on_step: impl FnMut(&Ground, u32, f32)) -> ShapingReport {
    let start = Instant::now();
    let sh = &tuning.shaping;
    let dt = sh.shaping_step.max(1e-3);
    let max_steps = (sh.shaping_years_max / dt).ceil() as u32;
    let mut report = ShapingReport::default();
    let mut out = Vec::new();
    let mut before = g.height.clone();
    let w = sh.settle_window.max(1) as u32;
    let mut checkpoint = g.height.clone();
    for step in 1..=max_steps {
        let r = &Routing::new(g);
        water::season(g, r, tuning, 0.25, &mut out);
        for (f, o) in g.flow.iter_mut().zip(&out) {
            *f = o * 4.0;
        }
        water::classify(g, r, tuning);
        erosion::erode(g, r, tuning, dt, 1.0);
        erosion::slump(g, tuning);
        erosion::carve(g, &Routing::new(g), tuning);
        report.rates.push(mean_change(&g.height, &before) / dt * 100.0);
        before.copy_from_slice(&g.height);
        report.steps = step;
        report.years = step as f32 * dt;
        on_step(g, step, *report.rates.last().unwrap());
        // Settled: the ground moved less than `shaping_settle` (net, so
        // sediment that settles and lifts again doesn't count) over the
        // last `settle_window` Steps.
        if step.is_multiple_of(w) {
            let net = mean_change(&g.height, &checkpoint) / (w as f32 * dt) * 100.0;
            report.window_rates.push(net);
            checkpoint.copy_from_slice(&g.height);
            if net < sh.shaping_settle {
                report.settled = true;
                break;
            }
        }
    }
    let r = Routing::new(g);
    settle_water(g, tuning, &r);
    // The steady Flow can make channels of Columns the last Step didn't
    // carve: cut those too.
    if erosion::carve(g, &r, tuning) > 0 {
        settle_water(g, tuning, &Routing::new(g));
    }
    light::warmth(g, tuning, seed);
    report.seconds = start.elapsed().as_secs_f32();
    report
}

/// The Present (epochs R1, 5): Seasons of water and soil on frozen ground.
pub struct Present {
    /// Seasons since the Present began.
    pub season: u64,
    routing: Routing,
    year: Vec<f32>,
    out: Vec<f32>,
}

pub const SEASONS_PER_YEAR: u64 = 4;

impl Present {
    /// Open the Present on a shaped Ground: its Light, Warmth and Moisture.
    pub fn new(g: &mut Ground, tuning: &Tuning, seed: u32) -> Self {
        let routing = Routing::new(g);
        derive(g, tuning, seed);
        Self { season: 0, routing, year: vec![0.0; g.len()], out: Vec::new() }
    }

    pub fn years(&self) -> f32 {
        self.season as f32 / SEASONS_PER_YEAR as f32
    }

    /// One Season. Returns the Columns whose top Layer changed kind.
    pub fn step(&mut self, g: &mut Ground, tuning: &Tuning) -> Vec<usize> {
        water::season(g, &self.routing, tuning, 1.0 / SEASONS_PER_YEAR as f32, &mut self.out);
        for (y, o) in self.year.iter_mut().zip(&self.out) {
            *y += o;
        }
        self.season += 1;
        if !self.season.is_multiple_of(SEASONS_PER_YEAR) {
            return Vec::new();
        }
        std::mem::swap(&mut g.flow, &mut self.year);
        self.year.iter_mut().for_each(|y| *y = 0.0);
        water::classify(g, &self.routing, tuning);
        water::moisture(g, tuning);
        // (Soil building keeps volume; `height` stays frozen as it is.)
        soil::build(g, tuning, 1.0)
    }

    /// Re-read the heights (after a test brush raised some ground).
    pub fn reroute(&mut self, g: &Ground) {
        self.routing = Routing::new(g);
    }
}

/// A World history run up to the start of the Present.
pub struct World {
    pub seed: u32,
    /// The Landform's result, before any water ran.
    pub landform: Ground,
    /// The ground after the Shaping (the frozen terrain).
    pub ground: Ground,
    pub report: ShapingReport,
    /// The Shaping came from a Snapshot.
    pub reused: bool,
}

/// Run the Landform and the Shaping for `seed`, or load the Shaping from a
/// Snapshot in `cache` whose key matches (and save one if not).
pub fn world(seed: u32, tuning: &Tuning, sea_level: f32, source: &Source, cache: Option<&Path>, on_step: impl FnMut(&Ground, u32, f32)) -> World {
    let mut land = landform(tuning, seed, sea_level, source.terrain);
    let key = snapshot::key(seed, sea_level, source.name, tuning);
    if let Some(dir) = cache
        && let Some((mut ground, report)) = snapshot::load(&dir.join(snapshot::file_name(seed, key)))
        && ground.n == land.n
    {
        light::warmth(&mut ground, tuning, seed);
        let r = Routing::new(&land);
        settle_water(&mut land, tuning, &r);
        return World { seed, landform: land, ground, report, reused: true };
    }
    let mut ground = land.clone();
    let report = shape(&mut ground, tuning, seed, on_step);
    if let Some(dir) = cache {
        let _ = std::fs::create_dir_all(dir);
        if let Err(e) = snapshot::save(&dir.join(snapshot::file_name(seed, key)), &ground, &report) {
            eprintln!("living: could not save the Shaping Snapshot: {e}");
        }
    }
    let r = Routing::new(&land);
    settle_water(&mut land, tuning, &r);
    World { seed, landform: land, ground, report, reused: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::WaterKind;

    fn small() -> Tuning {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 256.0;
        t.shaping.shaping_years_max = 300.0;
        t
    }

    /// Two hills and a valley running down to the sea at -z.
    fn hills(x: f32, z: f32) -> (f32, Surface) {
        let h = 4.0 + (z + 128.0) * 0.12 + (x * 0.05).sin() * 6.0 + (x * 0.013 + z * 0.02).cos() * 4.0;
        (h, if h < 2.5 { Surface::Beach } else { Surface::Soil })
    }

    #[test]
    fn the_same_seed_shapes_the_same_ground() {
        let t = small();
        let src = Source { name: "test", terrain: &hills };
        let a = world(3, &t, 1.0, &src, None, |_, _, _| {});
        let b = world(3, &t, 1.0, &src, None, |_, _, _| {});
        assert_eq!(a.ground.height, b.ground.height);
        assert_eq!(a.ground.flow, b.ground.flow);
        assert_eq!(a.report.rates, b.report.rates);
    }

    #[test]
    fn the_present_keeps_the_ground_and_its_rivers_still() {
        let t = small();
        let src = Source { name: "test", terrain: &hills };
        let mut w = world(3, &t, 1.0, &src, None, |_, _, _| {});
        let g = &mut w.ground;
        let mut p = Present::new(g, &t, 3);
        for _ in 0..4 {
            p.step(g, &t);
        }
        let (h, kinds) = (g.height.clone(), g.water_kind.clone());
        for _ in 0..40 {
            p.step(g, &t);
        }
        assert_eq!(g.height, h);
        let moved = kinds.iter().zip(&g.water_kind).filter(|(a, b)| a != b && (matches!(a, WaterKind::River | WaterKind::Lake) || matches!(b, WaterKind::River | WaterKind::Lake))).count();
        assert_eq!(moved, 0);
    }

    #[test]
    fn a_snapshot_is_reused_when_only_the_present_changes() {
        let t = small();
        let src = Source { name: "test", terrain: &hills };
        let dir = std::env::temp_dir().join(format!("living-snap-{}", std::process::id()));
        let a = world(5, &t, 1.0, &src, Some(&dir), |_, _, _| {});
        let mut t2 = t.clone();
        t2.present.horizon_range += 5.0;
        let b = world(5, &t2, 1.0, &src, Some(&dir), |_, _, _| {});
        let mut t3 = t.clone();
        t3.shaping.carry_rate *= 1.5;
        let c = world(5, &t3, 1.0, &src, Some(&dir), |_, _, _| {});
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!a.reused && b.reused && !c.reused);
        assert_eq!(a.ground.height, b.ground.height);
        assert_eq!(a.ground.stack[100].top(), b.ground.stack[100].top());
    }
}
