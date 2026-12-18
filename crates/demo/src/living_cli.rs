//! The living ecosystem's headless commands (no window):
//!
//! - `--living-shape DIR [--seed N] [--living-years Y] [--living-frames F]
//!   [--living-fresh]`: run the World history for a seed and write what each
//!   Epoch made, to judge them one by one: `DIR/landform/`, `DIR/shaping/`
//!   and `DIR/present/` hold a PNG map of every field (and `change.png`,
//!   the ground worn down or built up since the Landform);
//!   `DIR/shaping/frames/` is the Shaping's timelapse (F frames, 24 by
//!   default); `DIR/greening/` adds the plant maps (Species, Forms,
//!   canopy, vigor) and `DIR/greening/frames/` its timelapse;
//!   `DIR/report.txt` has the numbers and every Species; `DIR/index.html`
//!   shows it all side by side. The Greening runs until Settled, or
//!   `--living-greening-years G`; the Present runs Y Years (10) with its
//!   plants. The Shaping and the Greening are reused from their Snapshots
//!   (in `target/living`) unless `--living-fresh`.
//!   `--living-tuning PATH` reads another tuning file (both commands).
//! - `--living-check`: the slice 0 acceptance checks
//!   (`docs/design/ecosystem/roadmap.md`) on seeds 7 (the default), 11 and
//!   23, each printed PASS or FAIL with its numbers. Takes a few minutes.
//! - `--living-check-flora`: the slice 1 (plants) acceptance checks on the
//!   same seeds, each Greening run 300 Years (Snapshots reused, unless
//!   `--living-fresh` for the Greenings). Takes several minutes per seed on
//!   its first run.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use facet::living::{self, Living, ecosystem};
use ecosystem::epochs::{self, Present};
use ecosystem::greening;
use ecosystem::maps::{self, Field, FloraField, Scales};
use ecosystem::{Ground, Kind, Tuning, WaterKind, stats};

use crate::SEA_LEVEL;
use crate::args::{arg, flag};

/// The tuning file (`--living-tuning PATH`, or the shipped one), or the
/// compiled-in defaults if it doesn't read.
pub fn tuning() -> Tuning {
    let path = arg::<String>("--living-tuning").map(PathBuf::from).unwrap_or_else(ecosystem::tuning::default_path);
    Tuning::load(&path).unwrap_or_else(|e| {
        eprintln!("living: {e}; using the shipped tuning");
        Tuning::shipped()
    })
}

/// Run whichever living command was asked for; false if none was.
pub fn run() -> bool {
    if let Some(dir) = arg::<String>("--living-shape") {
        shape(Path::new(&dir));
        true
    } else if flag("--living-check") {
        std::process::exit(if check() { 0 } else { 1 });
    } else if flag("--living-check-flora") {
        std::process::exit(if check_flora() { 0 } else { 1 });
    } else {
        false
    }
}

fn progress(step: u32, rate: f32, years: f32) {
    if step.is_multiple_of(25) {
        eprintln!("  Shaping: Step {step} ({years} Years), mean change {rate:.4} m per century");
    }
}

fn shape(dir: &Path) {
    let seed: u32 = arg("--seed").unwrap_or(7);
    let years: u32 = arg("--living-years").unwrap_or(10);
    let frames: u32 = arg("--living-frames").unwrap_or(24);
    let t = tuning();
    let cache = (!flag("--living-fresh")).then(living::default_cache);
    std::fs::create_dir_all(dir.join("shaping/frames")).expect("output folder");
    eprintln!("living: seed {seed}, Living map {} m at {} m Columns", t.landform.living_map_size, t.landform.cell_size);
    let max_steps = (t.shaping.shaping_years_max / t.shaping.shaping_step).ceil() as u32;
    let every = (max_steps / frames.max(1)).max(1);
    let mut frame_files = Vec::new();
    let mut scales: Option<Scales> = None;
    let start = Instant::now();
    let w = living::history(seed, &t, SEA_LEVEL, cache.as_deref(), |g, step, rate| {
        progress(step, rate, step as f32 * t.shaping.shaping_step);
        if step.is_multiple_of(every) {
            let s = *scales.get_or_insert_with(|| Scales::for_run(g, &t));
            let name = format!("shaping/frames/year-{:05}.png", (step as f32 * t.shaping.shaping_step) as u32);
            maps::write_png(&dir.join(&name), g.n, g.n, &maps::render(g, Field::Relief, &s)).expect("frame");
            frame_files.push(name);
        }
    });
    eprintln!("living: history to the Present's start in {:.1} s{}", start.elapsed().as_secs_f32(), if w.reused { " (Shaping from its Snapshot)" } else { "" });
    let s = Scales::for_run(&w.landform, &t);
    let mut report = String::new();
    let r = &w.report;
    let _ = writeln!(report, "Living map, seed {seed}: {} m square, {} m Columns ({} x {})", t.landform.living_map_size, t.landform.cell_size, w.ground.n, w.ground.n);
    let _ = writeln!(report, "Tuning: {}", arg::<String>("--living-tuning").map(PathBuf::from).unwrap_or_else(ecosystem::tuning::default_path).display());

    // Landform.
    let mut land = w.landform.clone();
    epochs::derive(&mut land, &t, seed);
    let first = dir.join("shaping/frames/year-00000.png");
    maps::write_png(&first, land.n, land.n, &maps::render(&land, Field::Relief, &s)).expect("frame");
    frame_files.insert(0, "shaping/frames/year-00000.png".into());
    maps::write_epoch(&dir.join("landform"), &land, &s, None).expect("landform maps");
    let _ = writeln!(report, "\nLandform (one pass of Hills; water run on it unshaped, for comparison):");
    stats::summarize(&land, None).text(&mut report);

    // Shaping.
    let mut shaped = w.ground.clone();
    epochs::derive(&mut shaped, &t, seed);
    maps::write_epoch(&dir.join("shaping"), &shaped, &s, Some(&w.landform)).expect("shaping maps");
    let _ = writeln!(
        report,
        "\nShaping: {} Steps, {} Years, {} in {:.1} s{} (target {} s)",
        r.steps,
        r.years,
        if r.settled { "Settled" } else { "NOT settled (hit shaping_years_max)" },
        r.seconds,
        if w.reused { ", reused from its Snapshot" } else { "" },
        t.checks.shaping_target
    );
    stats::summarize(&shaped, Some(&w.landform)).text(&mut report);
    let _ = write!(report, "  mean change per Step (m per century), every {} Steps:", (r.rates.len() / 20).max(1));
    for (k, v) in r.rates.iter().enumerate().step_by((r.rates.len() / 20).max(1)) {
        let _ = write!(report, " {}:{v:.4}", k + 1);
    }
    let _ = writeln!(report);
    let _ = write!(report, "  net mean change per settle_window of {} Steps (m per century):", t.shaping.settle_window);
    for v in &r.window_rates {
        let _ = write!(report, " {v:.4}");
    }
    let _ = writeln!(report, " (Settled under {})", t.shaping.shaping_settle);
    match stats::rivers_reach_outlets(&shaped) {
        Ok(n) => {
            let _ = writeln!(report, "  every River reaches the Sea, a Lake or the edge ({n} River heads checked)");
        }
        Err(e) => {
            let _ = writeln!(report, "  RIVER PROBLEM: {e}");
        }
    }

    // Greening.
    let limit: Option<u32> = arg("--living-greening-years");
    let green_years = limit.unwrap_or(t.greening.greening_years_max as u32).min(t.greening.greening_years_max as u32).max(1);
    let green_every = (green_years / frames.max(1)).max(1);
    let mut green_frames = Vec::new();
    std::fs::create_dir_all(dir.join("greening/frames")).expect("output folder");
    let start = Instant::now();
    let (mut ground, mut flora, gr, reused) = greening::greened(&w.ground, &t, seed, living::HILLS_SOURCE, limit, cache.as_deref(), |g, f| {
        if f.year.is_multiple_of(25) {
            let pf = f.per_form();
            eprintln!("  Greening: Year {}, {} Species alive, plants {:?}, {:.0} s", f.year, f.book.alive().count(), pf, start.elapsed().as_secs_f32());
        }
        if f.year.is_multiple_of(green_every) {
            let name = format!("greening/frames/year-{:05}.png", f.year);
            maps::write_png(&dir.join(&name), g.n, g.n, &maps::render_flora(g, f, FloraField::Species)).expect("frame");
            green_frames.push(name);
        }
    });
    if reused {
        // A reused Greening has no frames of its own this run: keep the
        // ones from the run that made it, if this folder has them.
        let mut found: Vec<String> = std::fs::read_dir(dir.join("greening/frames")).map(|d| d.filter_map(|e| e.ok()).map(|e| format!("greening/frames/{}", e.file_name().to_string_lossy())).collect()).unwrap_or_default();
        found.sort();
        green_frames = found;
    }
    maps::write_epoch(&dir.join("greening"), &ground, &s, Some(&w.landform)).expect("greening maps");
    maps::write_flora(&dir.join("greening"), &ground, &flora).expect("greening plant maps");
    let _ = writeln!(report);
    greening::describe(&gr, &flora, &mut report);
    if reused {
        let _ = writeln!(report, "  (reused from its Snapshot)");
    }
    stats::summarize(&ground, Some(&w.landform)).text(&mut report);

    // Present.
    flora.evolve = false;
    let mut present = Present::new(&mut ground, &t, seed);
    for _ in 0..years * epochs::SEASONS_PER_YEAR as u32 {
        present.step(&mut ground, &t);
        if present.season.is_multiple_of(epochs::SEASONS_PER_YEAR) {
            flora.year(&mut ground, &t);
        }
    }
    maps::write_epoch(&dir.join("present"), &ground, &s, Some(&w.landform)).expect("present maps");
    maps::write_flora(&dir.join("present"), &ground, &flora).expect("present plant maps");
    let _ = writeln!(report, "\nPresent after {years} Years (ecology only: no Mutation, heights frozen):");
    let pf = flora.per_form();
    let _ = writeln!(report, "  {} Species alive; plants: {} Swards, {} Flowers, {} Bushes, {} Trees, {} Vines", flora.book.alive().count(), pf[0], pf[1], pf[2], pf[3], pf[4]);
    stats::summarize(&ground, Some(&w.landform)).text(&mut report);

    let _ = writeln!(report, "\nNot yet simulated: Wilding (slice 2).");
    std::fs::write(dir.join("report.txt"), &report).expect("report");
    maps::write_viewer(dir, &["landform", "shaping", "greening", "present"], &[("Shaping", frame_files), ("Greening (Species)", green_frames)], &report).expect("viewer");
    print!("{report}");
    println!("\nOpen {} to see every Epoch.", dir.join("index.html").display());
}

struct Checks {
    all: bool,
}

impl Checks {
    fn say(&mut self, ok: bool, what: &str, detail: String) {
        self.all &= ok;
        println!("{} {what}: {detail}", if ok { "PASS" } else { "FAIL" });
    }
}

fn bytes_of_maps(g: &Ground, s: &Scales) -> Vec<u8> {
    Field::ALL.iter().flat_map(|&f| maps::render(g, f, s)).collect()
}

/// The slice 0 acceptance checks. True if all pass.
fn check() -> bool {
    let t = tuning();
    let mut c = Checks { all: true };
    let cache: PathBuf = std::env::temp_dir().join(format!("facet-living-check-{}", std::process::id()));
    let seeds = [7u32, 11, 23];
    for (k, &seed) in seeds.iter().enumerate() {
        println!("\nSeed {seed}:");
        let w = living::history(seed, &t, SEA_LEVEL, Some(&cache), |_, step, rate| progress(step, rate, step as f32 * t.shaping.shaping_step));
        let r = &w.report;
        let mut shaped = w.ground.clone();
        epochs::derive(&mut shaped, &t, seed);
        let s = Scales::for_run(&w.landform, &t);
        match stats::rivers_reach_outlets(&shaped) {
            Ok(n) => c.say(n > 0, "every River reaches the Sea, a Lake or the edge, never uphill", format!("{n} River heads followed")),
            Err(e) => c.say(false, "every River reaches the Sea, a Lake or the edge, never uphill", e),
        }
        let sum = stats::summarize(&shaped, Some(&w.landform));
        c.say(sum.valley_soil > sum.ridge_soil, "valley floors have deeper soil than ridges", format!("{:.2} m vs {:.2} m", sum.valley_soil, sum.ridge_soil));
        c.say(sum.mouths > 0 && sum.mouth_deposit > 0.0, "river mouths have deposits", format!("{} mouths, ground built up {:.2} m around them", sum.mouths, sum.mouth_deposit));
        if k > 0 {
            continue;
        }
        // The default seed: everything else.
        c.say(
            r.settled && r.seconds <= t.checks.shaping_target,
            "the Shaping ends Settled within shaping_target",
            format!("{} after {} Years in {:.1} s (target {} s)", if r.settled { "Settled" } else { "not Settled" }, r.years, r.seconds, t.checks.shaping_target),
        );
        let again = living::history(seed, &t, SEA_LEVEL, None, |_, _, _| {});
        let mut again_g = again.ground;
        epochs::derive(&mut again_g, &t, seed);
        c.say(bytes_of_maps(&shaped, &s) == bytes_of_maps(&again_g, &s), "the same seed gives the same maps, byte for byte", "two fresh Shapings compared".into());
        let mut t2 = t.clone();
        t2.present.horizon_range += 7.0;
        let reused = living::history(seed, &t2, SEA_LEVEL, Some(&cache), |_, _, _| {});
        c.say(reused.reused, "a Present-only tuning change reuses the Shaping Snapshot", format!("horizon_range {} -> {}", t.present.horizon_range, t2.present.horizon_range));

        // Digging in a lowland.
        let g = &shaped;
        let pit = (0..g.len())
            .filter(|&i| g.water_kind[i] == WaterKind::None && !g.is_edge(i) && g.height[i] > g.sea_level + 2.0 && g.slope(i) < 0.1 && g.stack[i].top() == Kind::Topsoil && g.stack[i].amount(Kind::Subsoil) > 0.3)
            .min_by(|&a, &b| g.height[a].total_cmp(&g.height[b]));
        if let Some(i) = pit {
            let (x, z) = g.world(i);
            let depth = g.soil_depth(i) + 1.0;
            let generator = Living::new(seed, Arc::new(RwLock::new(w.ground.clone())), t.present.edge_blend);
            let seen = generator.dig(x, z, depth, 0.25);
            let names: Vec<&str> = seen.iter().map(|&m| facet::Palette::default().look(m).name).collect();
            c.say(seen == [facet::mat::SOIL, facet::mat::SUBSOIL, facet::mat::STONE], "a lowland pit shows Topsoil over Subsoil over Bedrock", format!("at ({x}, {z}), {depth:.1} m down: {}", names.join(", ")));
        } else {
            c.say(false, "a lowland pit shows Topsoil over Subsoil over Bedrock", "no dry lowland Column with soil found".into());
        }

        // Faked Cover: one Shaping Step with and without it.
        let eroded = |cover: f32| {
            let mut g = w.ground.clone();
            g.cover.iter_mut().for_each(|v| *v = cover);
            let before = g.height.clone();
            let r = ecosystem::water::Routing::new(&g);
            ecosystem::erosion::erode(&mut g, &r, &t, t.shaping.shaping_step, 1.0);
            g.height.iter().zip(&before).map(|(a, b)| (a - b).abs() as f64).sum::<f64>()
        };
        let (bare, covered) = (eroded(0.0), eroded(1.0));
        let cut = (1.0 - covered / bare.max(1e-9)) as f32;
        c.say(
            (cut - t.shaping.cover_protection).abs() < 0.15,
            "faked Cover cuts erosion by about cover_protection",
            format!("full Cover everywhere cut one Step's ground change by {:.0}% (cover_protection {:.0}%)", cut * 100.0, t.shaping.cover_protection * 100.0),
        );

        // The Present: 100 Years, with faked Litter on some dry Columns.
        let mut g = w.ground.clone();
        let mut p = Present::new(&mut g, &t, seed);
        let littered: Vec<usize> = (0..g.len()).filter(|&i| g.water_kind[i] == WaterKind::None && g.stack[i].n > 0).step_by(997).collect();
        for &i in &littered {
            g.stack[i].push(Kind::Litter, 0.2);
            g.restack(i);
        }
        let start = Instant::now();
        for _ in 0..epochs::SEASONS_PER_YEAR {
            p.step(&mut g, &t);
        }
        let (h1, kinds1) = (g.height.clone(), g.water_kind.clone());
        for year in 2..=100 {
            for _ in 0..epochs::SEASONS_PER_YEAR {
                p.step(&mut g, &t);
            }
            if year == 50 {
                let humus = littered.iter().filter(|&&i| g.stack[i].amount(Kind::Humus) > t.shaping.min_layer).count();
                c.say(humus == littered.len(), "faked Litter becomes a Humus layer over 50 Years", format!("{humus} of {} littered Columns have Humus", littered.len()));
            }
        }
        let moved = g.height.iter().zip(&h1).filter(|(a, b)| a != b).count();
        let water_moved = kinds1.iter().zip(&g.water_kind).filter(|(a, b)| a != b && (matches!(a, WaterKind::River | WaterKind::Lake) || matches!(b, WaterKind::River | WaterKind::Lake))).count();
        c.say(moved == 0 && water_moved == 0, "in the Present, ground heights, Rivers and Lakes stay put over 100 Years", format!("{moved} heights and {water_moved} River or Lake Columns changed ({:.1} s for 100 Years)", start.elapsed().as_secs_f32()));
    }
    let _ = std::fs::remove_dir_all(&cache);
    println!("\n{}", if c.all { "All slice 0 checks PASS." } else { "Some slice 0 checks FAIL." });
    c.all
}

/// The mean of `f` over the land Columns where `keep` holds.
fn mean_where(g: &Ground, keep: impl Fn(usize) -> bool, f: impl Fn(usize) -> f32) -> f32 {
    let (mut sum, mut n) = (0.0f64, 0u32);
    for i in 0..g.len() {
        if g.water_kind[i] == WaterKind::None && keep(i) {
            sum += f(i) as f64;
            n += 1;
        }
    }
    if n == 0 { f32::NAN } else { (sum / n as f64) as f32 }
}

/// The slice 1 acceptance checks (`docs/design/ecosystem/roadmap.md`).
fn check_flora() -> bool {
    use ecosystem::flora::{Flora, Form};
    let t = tuning();
    let mut c = Checks { all: true };
    let cache = Some(living::default_cache());
    let years = t.greening.greening_years_min.max(1.0) as u32;
    let seeds = [7u32, 11, 23];
    for (k, &seed) in seeds.iter().enumerate() {
        println!("\nSeed {seed}:");
        let w = living::history(seed, &t, SEA_LEVEL, cache.as_deref(), |_, step, rate| progress(step, rate, step as f32 * t.shaping.shaping_step));
        let fresh = flag("--living-fresh");
        let (mut g, mut f, r, reused) = greening::greened(&w.ground, &t, seed, living::HILLS_SOURCE, Some(years), if fresh { None } else { cache.as_deref() }, |_, f: &Flora| {
            if f.year.is_multiple_of(50) {
                eprintln!("  Greening: Year {}, {} Species", f.year, f.book.alive().count());
            }
        });
        let alive = f.book.alive().count() as u32;
        let born = f.book.alive().filter(|s| s.parent.is_some()).count() as u32;
        c.say(alive >= t.checks.min_species_target, "at least min_species_target Species alive", format!("{alive} after {} Years (target {})", r.years, t.checks.min_species_target));
        c.say(born >= t.checks.min_born_species, "at least min_born_species of them born by Mutation", format!("{born} (target {})", t.checks.min_born_species));
        let shares = f.shares(&g);
        let (top, share) = shares.iter().enumerate().fold((0, 0.0f32), |b, (i, s)| if *s > b.1 { (i, *s) } else { b });
        let name = f.book.get(top as u32).map_or("none".into(), |s| s.name.clone());
        c.say(share <= 0.5, "no Species covers more than half the land", format!("the widest, {name}, covers {:.0}%", share * 100.0));
        let pf = f.per_form();
        c.say(pf.iter().all(|n| *n > 0), "every Form is alive", format!("{} Swards, {} Flowers, {} Bushes, {} Trees, {} Vines", pf[0], pf[1], pf[2], pf[3], pf[4]));
        let fr = &f;
        // Tree Species sorted by the water where they stand (flora R7).
        let mut water: std::collections::HashMap<u32, (f64, u32)> = Default::default();
        for p in f.plants.iter().filter(|p| p.form == Form::Tree) {
            let e = water.entry(p.species).or_default();
            e.0 += ecosystem::flora::wetness(&g, p.col as usize, &t) as f64;
            e.1 += 1;
        }
        let means: Vec<f32> = water.values().filter(|(_, n)| *n >= t.greening.genome.min_species_pop).map(|(w, n)| (*w / *n as f64) as f32).collect();
        let (dry, wet) = means.iter().fold((f32::MAX, f32::MIN), |(lo, hi), m| (lo.min(*m), hi.max(*m)));
        c.say(means.len() >= 2 && wet - dry >= 0.05, "Tree Species sort by water: wettest and driest differ by 0.05 or more", format!("{} Tree Species, mean water {dry:.2} to {wet:.2}", means.len()));
        let creeper = t.greening.form(Form::Vine).max_height;
        let climbing: Vec<_> = f.plants.iter().filter(|p| p.form == Form::Vine && p.height > creeper).collect();
        let hosted = climbing.iter().filter(|p| f.host(&g, p.col as usize).is_some()).count();
        c.say(!climbing.is_empty() && hosted * 2 > climbing.len(), "Vines climb: most Vines taller than a creeper stand next to a Tree", format!("{hosted} of {} climbing Vines", climbing.len()));
        let wooded = |i: usize| fr.patches[i].canopy >= 3.0;
        let (hw, ho) = (mean_where(&g, wooded, |i| g.stack[i].amount(Kind::Humus)), mean_where(&g, |i| !wooded(i), |i| g.stack[i].amount(Kind::Humus)));
        c.say(hw > ho, "more Humus under woods than in the open", format!("{:.1} mm under crowns 3 m and taller, {:.1} mm elsewhere", hw * 1000.0, ho * 1000.0));
        if k > 0 {
            continue;
        }
        // The default seed: everything else.
        if reused {
            println!("SKIP 300 Years of life within headless_target: the Greening came from its Snapshot (add --living-fresh to time it)");
        } else {
            c.say(r.seconds <= t.checks.headless_target, "300 Years of life within headless_target", format!("{:.1} s (target {} s)", r.seconds, t.checks.headless_target));
        }
        let short = |s: u32| {
            let (_, f, _, _) = greening::greened(&w.ground, &t, s, living::HILLS_SOURCE, Some(20), None, |_, _| {});
            f.plants.iter().map(|p| (p.col, p.species, p.height.to_bits(), p.dials.map(f32::to_bits))).collect::<Vec<_>>()
        };
        c.say(short(seed) == short(seed), "the same seed grows the same plants", "two fresh 20-Year Greenings compared".into());
        // The Present: no new Species, plants still grow and die.
        f.evolve = false;
        let ever = f.book.species.len();
        let mut p = Present::new(&mut g, &t, seed);
        let (mut sprouts, mut deaths) = (0, 0);
        for _ in 0..10 * epochs::SEASONS_PER_YEAR {
            p.step(&mut g, &t);
            if p.season.is_multiple_of(epochs::SEASONS_PER_YEAR) {
                f.year(&mut g, &t);
                sprouts += f.last.sprouts;
                deaths += f.last.deaths;
            }
        }
        c.say(f.book.species.len() == ever, "no new Species in the Present", format!("{ever} before 10 Years, {} after", f.book.species.len()));
        c.say(sprouts > 0 && deaths > 0, "plants still grow and die in the Present", format!("{sprouts} sprouts and {deaths} deaths in 10 Years"));
    }
    println!("\n{}", if c.all { "All slice 1 checks pass." } else { "Some slice 1 checks fail." });
    c.all
}
