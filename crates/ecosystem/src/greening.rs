//! The Greening (epochs R1 to R4, flora R22, R23): plants with evolution on
//! the shaped map, until the Species settle.
//!
//! - [`green`] places the founders and runs Years of Flora, each followed by
//!   soil building (Ground R14); every `greening_ground_years` Years erosion
//!   runs at `life_erosion_scale` on the Flow the Shaping froze (decisions
//!   O21, epochs R2), with Light recomputed once heights have moved
//!   `relight_change`. Water doesn't rerun: Rivers, Lakes and Moisture's
//!   base stay as the Shaping left them.
//!   It ends Settled when, over `settle_window` Steps, the Species count
//!   changes by under `species_settle` per century and no Species' land
//!   share by more than `share_settle` per century (decisions O25), not
//!   before `greening_years_min` (O43), or at
//!   `greening_years_max`, or at a caller's limit.
//! - [`save`] and [`load`] keep its result as a Snapshot keyed by the seed,
//!   the terrain source and the tuning through the Greening (epochs R4,
//!   decisions O23).

use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::epochs::derive;
use crate::erosion;
use crate::flora::{FORMS, Flora, Form, Plant};
use crate::genome::{Book, PLANT_DIALS, Species};
use crate::ground::Ground;
use crate::light;
use crate::snapshot::{get_columns, get_f32s, put_columns, put_f32s};
use crate::soil;
use crate::tuning::{Fnv, Through, Tuning};
use crate::water::Routing;

/// How the Greening went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GreeningReport {
    pub years: u32,
    pub settled: bool,
    /// Wall time (s), as first run.
    pub seconds: f32,
    /// Species alive after each Year.
    pub species: Vec<u32>,
    /// The largest land share any Species had after each Year.
    pub largest_share: Vec<f32>,
    /// Living plants of each Form after each Year (Swards for grass).
    pub per_form: Vec<[u32; FORMS]>,
    pub fires: u32,
    pub burned: u32,
    pub splits: u32,
    /// Wall time (s) spent in Flora, in the Ground's water and erosion, and
    /// in relighting (not saved in the Snapshot).
    pub flora_seconds: f32,
    pub ground_seconds: f32,
    pub light_seconds: f32,
}

/// Erosion, slumping and channel carving over `years` with life on it, at
/// `life_erosion_scale` (D10). The Shaping froze Flow, Rivers, Lakes and
/// Moisture's base (epochs R1, R2), so water isn't rerun: erosion reads the
/// frozen Flow, and plants the frozen Moisture.
pub fn ground_years(g: &mut Ground, t: &Tuning, years: f32) {
    let r = Routing::new(g);
    erosion::erode(g, &r, t, years, t.greening.life_erosion_scale);
    erosion::slump(g, t);
    // Keep the frozen Streams and Rivers one continuous cut (decisions O32).
    erosion::carve(g, &Routing::new(g), t);
}

/// Run the Greening on a shaped Ground. `limit` caps it at that many Years
/// (the slice 1 checks run 300). `on_year(g, flora)` is called after every
/// Year (for progress lines and timelapse frames).
pub fn green(g: &mut Ground, t: &Tuning, seed: u32, limit: Option<u32>, mut on_year: impl FnMut(&Ground, &Flora)) -> (Flora, GreeningReport) {
    let start = Instant::now();
    let gr = &t.greening;
    derive(g, t, seed);
    let mut flora = Flora::new(g, seed);
    flora.found(g, t);
    let mut report = GreeningReport::default();
    let years_per_step = gr.greening_step.round().max(1.0) as u32;
    let max_years = (gr.greening_years_max.max(1.0) as u32).min(limit.unwrap_or(u32::MAX));
    let ground_every = gr.greening_ground_years.round().max(1.0) as u32;
    let window = t.shaping.settle_window.max(1) as u32;
    let mut lit_heights = g.height.clone();
    let mut history: Vec<(u32, Vec<f32>)> = vec![(flora.book.alive().count() as u32, flora.shares(g))];
    let mut step = 0;
    while flora.year < max_years {
        for _ in 0..years_per_step {
            let clock = Instant::now();
            flora.year(g, t);
            soil::build(g, t, 1.0);
            report.flora_seconds += clock.elapsed().as_secs_f32();
            if flora.year.is_multiple_of(ground_every) {
                let clock = Instant::now();
                ground_years(g, t, ground_every as f32);
                report.ground_seconds += clock.elapsed().as_secs_f32();
                let moved = g.height.iter().zip(&lit_heights).any(|(a, b)| (a - b).abs() > t.present.relight_change);
                if moved {
                    let clock = Instant::now();
                    light::light(g, t);
                    lit_heights.copy_from_slice(&g.height);
                    report.light_seconds += clock.elapsed().as_secs_f32();
                }
            }
            report.fires += flora.last.fires;
            report.burned += flora.last.burned;
            report.splits += flora.last.splits;
            let shares = flora.shares(g);
            report.species.push(flora.book.alive().count() as u32);
            report.largest_share.push(shares.iter().copied().fold(0.0, f32::max));
            report.per_form.push(flora.per_form());
            on_year(g, &flora);
        }
        step += 1;
        history.push((flora.book.alive().count() as u32, flora.shares(g)));
        if step % window == 0 && flora.year as f32 >= gr.greening_years_min {
            let (then, now) = (&history[history.len() - 1 - window as usize], &history[history.len() - 1]);
            let century = 100.0 / (window * years_per_step) as f32;
            let count = (now.0 as f32 - then.0 as f32).abs() * century;
            let share = now.1.iter().enumerate().map(|(i, s)| (s - then.1.get(i).copied().unwrap_or(0.0)).abs()).fold(0.0, f32::max) * century;
            if count < gr.species_settle && share < gr.share_settle {
                report.settled = true;
                break;
            }
        }
    }
    // Light, Warmth and Moisture as a loaded Snapshot derives them.
    derive(g, t, seed);
    report.years = flora.year;
    report.seconds = start.elapsed().as_secs_f32();
    (flora, report)
}

/// Bumped whenever the simulation changes what a Greening Snapshot means.
const FORMAT: u32 = 1;
const MAGIC: &[u8; 8] = b"LIVGREN\0";

/// The key of the Greening for these inputs (epochs R4); `limit` is part of
/// it (a capped run is a different result).
pub fn key(seed: u32, sea_level: f32, source: &str, t: &Tuning, limit: Option<u32>) -> u64 {
    let mut h = Fnv::new();
    h.write(&FORMAT.to_le_bytes());
    // The Shaping's code version too: a Greening grown on an older Shaping
    // is stale with it.
    h.write(&crate::snapshot::FORMAT.to_le_bytes());
    h.write(&seed.to_le_bytes());
    h.write(&sea_level.to_bits().to_le_bytes());
    h.write(source.as_bytes());
    h.write(&t.key(Through::Greening).to_le_bytes());
    h.write(&limit.unwrap_or(0).to_le_bytes());
    h.finish()
}

pub fn file_name(seed: u32, key: u64) -> String {
    format!("greening-{seed}-{key:016x}.snap")
}

fn put_u32s(w: &mut impl Write, v: &[u32]) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(v.len() * 4);
    for x in v {
        buf.extend_from_slice(&x.to_le_bytes());
    }
    w.write_all(&buf)
}

fn get_u32s(r: &mut impl Read, len: usize) -> std::io::Result<Vec<u32>> {
    let mut buf = vec![0u8; len * 4];
    r.read_exact(&mut buf)?;
    Ok(buf.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect())
}

fn get_u32(r: &mut impl Read) -> Option<u32> {
    let mut u = [0u8; 4];
    r.read_exact(&mut u).ok()?;
    Some(u32::from_le_bytes(u))
}

/// Save the Greening's Ground, plants, Species and report.
pub fn save(path: &Path, g: &Ground, flora: &Flora, report: &GreeningReport) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        let mut w = DeflateEncoder::new(file, Compression::fast());
        w.write_all(MAGIC)?;
        put_u32s(&mut w, &[FORMAT, g.n as u32])?;
        put_f32s(&mut w, &[g.cell, g.origin, g.sea_level])?;
        put_columns(&mut w, g)?;
        put_u32s(&mut w, &[flora.seed, flora.year, flora.plants.len() as u32])?;
        w.write_all(&flora.next_id.to_le_bytes())?;
        for p in &flora.plants {
            w.write_all(&p.id.to_le_bytes())?;
            w.write_all(&[p.form as u8])?;
            put_u32s(&mut w, &[p.col, p.species, p.hard as u32])?;
            put_f32s(&mut w, &p.dials)?;
            put_f32s(&mut w, &[p.age, p.height, p.vigor, p.grazed])?;
            put_f32s(&mut w, &p.factors)?;
        }
        put_u32s(&mut w, &flora.sward_species)?;
        put_f32s(&mut w, &flora.sward_cover)?;
        put_f32s(&mut w, &flora.sward_vigor)?;
        put_f32s(&mut w, &flora.sward_dials.concat())?;
        put_u32s(&mut w, &[flora.book.species.len() as u32])?;
        for s in &flora.book.species {
            put_u32s(&mut w, &[s.name.len() as u32])?;
            w.write_all(s.name.as_bytes())?;
            w.write_all(&[s.kind])?;
            put_u32s(&mut w, &[s.parent.unwrap_or(u32::MAX), s.born_year, s.died_year.unwrap_or(u32::MAX), s.look.len() as u32])?;
            put_f32s(&mut w, &s.look)?;
            put_f32s(&mut w, &s.centre)?;
        }
        put_u32s(&mut w, &[report.years, report.settled as u32, report.fires, report.burned, report.splits])?;
        put_f32s(&mut w, &[report.seconds])?;
        put_u32s(&mut w, &report.species)?;
        put_f32s(&mut w, &report.largest_share)?;
        put_u32s(&mut w, &report.per_form.concat())?;
        w.finish()?.flush()?;
    }
    std::fs::rename(tmp, path)
}

/// A saved Greening, or `None` if missing or of another format. The
/// caller derives Light, Warmth and Moisture, then calls `Flora::refresh`.
pub fn load(path: &Path) -> Option<(Ground, Flora, GreeningReport)> {
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut r = DeflateDecoder::new(file);
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).ok()?;
    if &magic != MAGIC || get_u32(&mut r)? != FORMAT {
        return None;
    }
    let n = get_u32(&mut r)? as usize;
    let head = get_f32s(&mut r, 3).ok()?;
    let g = get_columns(&mut r, n, [head[0], head[1], head[2]])?;
    let (seed, year, count) = (get_u32(&mut r)?, get_u32(&mut r)?, get_u32(&mut r)? as usize);
    let mut u8b = [0u8; 8];
    r.read_exact(&mut u8b).ok()?;
    let mut flora = Flora::new(&g, seed);
    flora.year = year;
    flora.next_id = u64::from_le_bytes(u8b);
    for _ in 0..count {
        r.read_exact(&mut u8b).ok()?;
        let id = u64::from_le_bytes(u8b);
        let mut f = [0u8; 1];
        r.read_exact(&mut f).ok()?;
        let u = get_u32s(&mut r, 3).ok()?;
        let dials = get_f32s(&mut r, PLANT_DIALS).ok()?;
        let v = get_f32s(&mut r, 4).ok()?;
        let factors = get_f32s(&mut r, 4).ok()?;
        flora.plants.push(Plant {
            id,
            form: Form::from_u8(f[0]),
            col: u[0],
            species: u[1],
            hard: u[2] as u16,
            dials: dials.try_into().ok()?,
            age: v[0],
            height: v[1],
            vigor: v[2],
            grazed: v[3],
            factors: factors.try_into().ok()?,
        });
    }
    let len = g.len();
    flora.sward_species = get_u32s(&mut r, len).ok()?;
    flora.sward_cover = get_f32s(&mut r, len).ok()?;
    flora.sward_vigor = get_f32s(&mut r, len).ok()?;
    let dials = get_f32s(&mut r, len * PLANT_DIALS).ok()?;
    flora.sward_dials = dials.as_chunks::<PLANT_DIALS>().0.to_vec();
    let species = get_u32(&mut r)?;
    let mut book = Book::default();
    for id in 0..species {
        let len = get_u32(&mut r)? as usize;
        let mut name = vec![0u8; len];
        r.read_exact(&mut name).ok()?;
        let mut kind = [0u8; 1];
        r.read_exact(&mut kind).ok()?;
        let u = get_u32s(&mut r, 4).ok()?;
        let look = get_f32s(&mut r, u[3] as usize).ok()?;
        let centre = get_f32s(&mut r, u[3] as usize).ok()?;
        let opt = |v: u32| (v != u32::MAX).then_some(v);
        book.species.push(Species { id, name: String::from_utf8(name).ok()?, kind: kind[0], parent: opt(u[0]), born_year: u[1], died_year: opt(u[2]), look, centre, members: 0, gap: 0.0 });
    }
    flora.book = book;
    let h = get_u32s(&mut r, 5).ok()?;
    let seconds = get_f32s(&mut r, 1).ok()?[0];
    let years = h[0] as usize;
    let report = GreeningReport {
        years: h[0],
        settled: h[1] != 0,
        fires: h[2],
        burned: h[3],
        splits: h[4],
        seconds,
        species: get_u32s(&mut r, years).ok()?,
        largest_share: get_f32s(&mut r, years).ok()?,
        per_form: get_u32s(&mut r, years * FORMS).ok()?.as_chunks::<FORMS>().0.to_vec(),
        ..GreeningReport::default()
    };
    Some((g, flora, report))
}

/// The Greening for a shaped Ground: loaded from a Snapshot in `cache` whose
/// key matches, or run (and saved). Returns the greened Ground, its Flora
/// (canopy rebuilt, evolution still on), the report, and whether it was
/// reused.
pub fn greened(shaped: &Ground, t: &Tuning, seed: u32, source: &str, limit: Option<u32>, cache: Option<&Path>, on_year: impl FnMut(&Ground, &Flora)) -> (Ground, Flora, GreeningReport, bool) {
    let key = key(seed, shaped.sea_level, source, t, limit);
    if let Some(dir) = cache
        && let Some((mut g, mut flora, report)) = load(&dir.join(file_name(seed, key)))
        && g.n == shaped.n
    {
        derive(&mut g, t, seed);
        flora.refresh(&mut g, t);
        return (g, flora, report, true);
    }
    let mut g = shaped.clone();
    let (flora, report) = green(&mut g, t, seed, limit, on_year);
    if let Some(dir) = cache {
        let _ = std::fs::create_dir_all(dir);
        if let Err(e) = save(&dir.join(file_name(seed, key)), &g, &flora, &report) {
            eprintln!("living: could not save the Greening Snapshot: {e}");
        }
    }
    (g, flora, report, false)
}

/// The report as text (for `--living-shape`'s report and the checks).
pub fn describe(report: &GreeningReport, flora: &Flora, out: &mut String) {
    use std::fmt::Write as _;
    let _ = writeln!(out, "Greening: {} Years, {} in {:.1} s", report.years, if report.settled { "Settled" } else { "not Settled" }, report.seconds);
    if report.flora_seconds > 0.0 {
        let _ = writeln!(out, "  time: Flora and soil {:.1} s, erosion {:.1} s, relighting {:.1} s", report.flora_seconds, report.ground_seconds, report.light_seconds);
    }
    let pf = flora.per_form();
    let _ = writeln!(out, "  plants: {} Swards, {} Shrubs, {} Broadleaves, {} Pines, {} Palms", pf[0], pf[1], pf[2], pf[3], pf[4]);
    let _ = writeln!(out, "  {} fires burned {} Columns; {} Species split off", report.fires, report.burned, report.splits);
    let every = (report.years as usize / 10).max(1);
    let line: Vec<String> = report.species.iter().enumerate().filter(|(i, _)| (i + 1) % every == 0).map(|(i, n)| format!("{}:{}", i + 1, n)).collect();
    let _ = writeln!(out, "  Species alive by Year: {}", line.join(" "));
    let born = flora.book.alive().filter(|s| s.parent.is_some()).count();
    let _ = writeln!(out, "  Species ({} ever, {} alive: {} founders, {born} born by Mutation):", flora.book.species.len(), flora.book.alive().count(), flora.book.alive().count() - born);
    for s in &flora.book.species {
        let parent = s.parent.and_then(|p| flora.book.get(p)).map(|p| format!(", from {} in Year {}", p.name, s.born_year)).unwrap_or_default();
        let end = s.died_year.map(|y| format!("died out in Year {y}")).unwrap_or_else(|| format!("{} alive", s.members));
        let dials: Vec<String> = s.centre.iter().map(|v| format!("{v:.2}")).collect();
        let _ = writeln!(out, "    {:<22} {:<9} {end}{parent}; Dials [{}], gap {:.3}", s.name, Form::from_u8(s.kind).name(), dials.join(" "), s.gap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};

    fn small() -> Tuning {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 192.0;
        t.greening.greening_years_max = 40.0;
        t
    }

    fn hills(x: f32, z: f32) -> (f32, Surface) {
        let h = 4.0 + (z + 96.0) * 0.1 + (x * 0.05).sin() * 3.0;
        (h, if h < 2.5 { Surface::Beach } else { Surface::Soil })
    }

    #[test]
    fn a_greening_snapshot_loads_back_the_same_plants() {
        let t = small();
        let mut g = landform(&t, 4, 1.0, &hills);
        let r = Routing::new(&g);
        crate::epochs::settle_water(&mut g, &t, &r);
        let dir = std::env::temp_dir().join(format!("living-green-{}", std::process::id()));
        let (ga, fa, ra, reused_a) = greened(&g, &t, 4, "test", Some(25), Some(&dir), |_, _| {});
        let (gb, fb, rb, reused_b) = greened(&g, &t, 4, "test", Some(25), Some(&dir), |_, _| {});
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!reused_a && reused_b);
        assert_eq!(ra.years, 25);
        assert_eq!(ra.species, rb.species);
        assert_eq!(fa.plants, fb.plants);
        assert_eq!(fa.sward_species, fb.sward_species);
        assert_eq!(fa.book.species.iter().map(|s| &s.name).collect::<Vec<_>>(), fb.book.species.iter().map(|s| &s.name).collect::<Vec<_>>());
        let worst = ga.height.iter().zip(&gb.height).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-3, "heights differ by {worst}");
        assert_eq!(ga.shade, gb.shade);
    }
}
