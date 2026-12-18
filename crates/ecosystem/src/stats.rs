//! Measures of a Ground, for judging an Epoch (the run report) and for the
//! slice 0 acceptance checks (`docs/design/ecosystem/roadmap.md`).

use std::fmt::Write;

use crate::ground::{Ground, WaterKind};
use crate::water::Routing;

/// What one Epoch's Ground looks like, in numbers.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub max_flow: f32,
    pub streams: usize,
    pub rivers: usize,
    pub lake_columns: usize,
    pub lakes: usize,
    pub sea_columns: usize,
    pub mean_soil: f32,
    pub valley_soil: f32,
    pub ridge_soil: f32,
    pub mean_moisture: f32,
    pub mean_light: f32,
    pub mean_slope_deg: f32,
    /// Mean and largest |height change| since the Landform (m).
    pub mean_change: f32,
    pub max_cut: f32,
    pub max_fill: f32,
    /// River mouths, and how much ground built up around them (m, mean).
    pub mouths: usize,
    pub mouth_deposit: f32,
}

/// Height above the mean of the square `2r + 1` Columns around (m), by
/// an integral image.
fn relative_height(g: &Ground, r: usize) -> Vec<f32> {
    let n = g.n;
    let mut sum = vec![0.0f64; (n + 1) * (n + 1)];
    for z in 0..n {
        let mut row = 0.0f64;
        for x in 0..n {
            row += g.height[x + z * n] as f64;
            sum[(x + 1) + (z + 1) * (n + 1)] = sum[(x + 1) + z * (n + 1)] + row;
        }
    }
    let mut out = vec![0.0; g.len()];
    for z in 0..n {
        for x in 0..n {
            let (x0, x1, z0, z1) = (x.saturating_sub(r), (x + r + 1).min(n), z.saturating_sub(r), (z + r + 1).min(n));
            let s = sum[x1 + z1 * (n + 1)] - sum[x0 + z1 * (n + 1)] - sum[x1 + z0 * (n + 1)] + sum[x0 + z0 * (n + 1)];
            let mean = s / ((x1 - x0) * (z1 - z0)) as f64;
            out[x + z * n] = g.height[x + z * n] - mean as f32;
        }
    }
    out
}

/// Valley floors and ridge tops: of the dry land Columns, the lowest and
/// highest tenth by height above their surroundings (32 Columns across).
pub fn valleys_and_ridges(g: &Ground) -> (Vec<usize>, Vec<usize>) {
    let rel = relative_height(g, 16);
    let mut land: Vec<usize> = (0..g.len()).filter(|&i| g.water_kind[i] == WaterKind::None && !g.is_edge(i) && g.height[i] > g.sea_level).collect();
    land.sort_by(|&a, &b| rel[a].total_cmp(&rel[b]).then(a.cmp(&b)));
    let tenth = land.len() / 10;
    (land[..tenth].to_vec(), land[land.len() - tenth..].to_vec())
}

fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (s, k) = v.fold((0.0f64, 0usize), |(s, k), x| (s + x as f64, k + 1));
    if k == 0 { 0.0 } else { (s / k as f64) as f32 }
}

/// Count connected groups of Columns matching `is`.
fn groups(g: &Ground, is: impl Fn(usize) -> bool) -> usize {
    let mut seen = vec![false; g.len()];
    let mut count = 0;
    let mut stack = Vec::new();
    for i in 0..g.len() {
        if seen[i] || !is(i) {
            continue;
        }
        count += 1;
        seen[i] = true;
        stack.push(i);
        while let Some(c) = stack.pop() {
            for (nb, _) in g.neighbours(c) {
                if !seen[nb] && is(nb) {
                    seen[nb] = true;
                    stack.push(nb);
                }
            }
        }
    }
    count
}

/// River mouths: River Columns next to a Lake or the Sea.
pub fn mouths(g: &Ground) -> Vec<usize> {
    (0..g.len())
        .filter(|&i| g.water_kind[i] == WaterKind::River && g.neighbours(i).any(|(nb, _)| matches!(g.water_kind[nb], WaterKind::Lake | WaterKind::Sea)))
        .collect()
}

pub fn summarize(g: &Ground, before: Option<&Ground>) -> Summary {
    let count = |k: WaterKind| g.water_kind.iter().filter(|&&w| w == k).count();
    let (valley, ridge) = valleys_and_ridges(g);
    let mut s = Summary {
        max_flow: g.flow.iter().copied().fold(0.0, f32::max),
        streams: count(WaterKind::Stream),
        rivers: count(WaterKind::River),
        lake_columns: count(WaterKind::Lake),
        lakes: groups(g, |i| g.water_kind[i] == WaterKind::Lake),
        sea_columns: count(WaterKind::Sea),
        mean_soil: mean((0..g.len()).map(|i| g.soil_depth(i))),
        valley_soil: mean(valley.iter().map(|&i| g.soil_depth(i))),
        ridge_soil: mean(ridge.iter().map(|&i| g.soil_depth(i))),
        mean_moisture: mean(g.moisture.iter().copied()),
        mean_light: mean(g.light.iter().copied()),
        mean_slope_deg: mean((0..g.len()).map(|i| g.slope(i).atan().to_degrees())),
        ..Summary::default()
    };
    if let Some(b) = before {
        s.mean_change = mean(g.height.iter().zip(&b.height).map(|(a, b)| (a - b).abs()));
        for (a, b) in g.height.iter().zip(&b.height) {
            s.max_cut = s.max_cut.max(b - a);
            s.max_fill = s.max_fill.max(a - b);
        }
        let m = mouths(g);
        s.mouths = m.len();
        s.mouth_deposit = mean(m.iter().flat_map(|&i| around(g, i, 3)).filter(|&i| matches!(g.water_kind[i], WaterKind::Lake | WaterKind::Sea)).map(|i| g.height[i] - b.height[i]));
    }
    s
}

/// Columns within `r` cells (square) of `i`.
fn around(g: &Ground, i: usize, r: isize) -> impl Iterator<Item = usize> + '_ {
    let (x, z) = g.xz(i);
    let n = g.n as isize;
    (-r..=r).flat_map(move |dz| (-r..=r).map(move |dx| (x as isize + dx, z as isize + dz))).filter(move |&(x, z)| x >= 0 && z >= 0 && x < n && z < n).map(move |(x, z)| (x + z * n) as usize)
}

impl Summary {
    pub fn text(&self, out: &mut String) {
        let _ = writeln!(out, "  largest Flow {:.0} m3 per Year", self.max_flow);
        let _ = writeln!(out, "  water: {} Stream and {} River Columns, {} Lakes ({} Columns), {} Sea Columns", self.streams, self.rivers, self.lakes, self.lake_columns, self.sea_columns);
        let _ = writeln!(out, "  soil: mean {:.2} m; valley floors {:.2} m, ridge tops {:.2} m (lowest and highest tenth of dry land against its surroundings)", self.mean_soil, self.valley_soil, self.ridge_soil);
        let _ = writeln!(out, "  mean slope {:.1} deg, Moisture {:.2}, Light {:.2}", self.mean_slope_deg, self.mean_moisture, self.mean_light);
        if self.mean_change > 0.0 {
            let _ = writeln!(out, "  ground change since the Landform: mean {:.2} m, deepest cut {:.1} m, deepest fill {:.1} m", self.mean_change, self.max_cut, self.max_fill);
            let _ = writeln!(out, "  {} river mouths, ground built up around them by {:.2} m on average", self.mouths, self.mouth_deposit);
        }
    }
}

/// Every River runs, never uphill, to the Sea, a Lake or the map edge.
/// Returns the first River Column that doesn't, if any.
pub fn rivers_reach_outlets(g: &Ground) -> Result<usize, String> {
    let r = Routing::new(g);
    let mut ok = vec![false; g.len()];
    let mut recv = Vec::new();
    let mut path = Vec::new();
    let mut checked = 0;
    for start in 0..g.len() {
        if g.water_kind[start] != WaterKind::River || ok[start] {
            continue;
        }
        checked += 1;
        path.clear();
        let mut c = start;
        loop {
            path.push(c);
            if ok[c] || matches!(g.water_kind[c], WaterKind::Lake | WaterKind::Sea) || g.is_edge(c) {
                break;
            }
            r.receivers(g, c, true, &mut recv);
            let Some(&(next, _)) = recv.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
                return Err(format!("River Column {:?} has nowhere to go", g.xz(c)));
            };
            if r.level[next] > r.level[c] {
                return Err(format!("River at {:?} runs uphill", g.xz(c)));
            }
            if path.len() > g.len() {
                return Err(format!("River from {:?} runs in a loop", g.xz(start)));
            }
            c = next;
        }
        for &p in &path {
            ok[p] = true;
        }
    }
    Ok(checked)
}

/// One Column in words: its Layers top down, water and conditions (for
/// the game's Column inspect).
pub fn describe(g: &Ground, i: usize) -> String {
    let mut s = String::new();
    let (x, z) = g.world(i);
    let _ = writeln!(s, "Column ({x:.0}, {z:.0}), ground {:.2} m, soil {:.2} m", g.height[i], g.soil_depth(i));
    for (k, t) in g.stack[i].layers().rev() {
        let _ = writeln!(s, "  {:<8} {:.2} m", k.name(), t);
    }
    let _ = writeln!(s, "  Bedrock  below {:.2} m", g.bedrock[i]);
    let water = match g.water_kind[i] {
        WaterKind::None => "none".to_string(),
        WaterKind::Lake => format!("Lake, surface {:.2} m", g.level[i]),
        WaterKind::Sea => "Sea".to_string(),
        k => format!("{k:?}"),
    };
    let _ = writeln!(s, "Water {water}; Flow {:.0} m3/Year; soil water {:.3} m", g.flow[i], g.water[i]);
    let _ = write!(s, "Moisture {:.2}  Light {:.2}  Warmth {:.1} C  Cover {:.2}  Shade {:.2}", g.moisture[i], g.light[i], g.warmth[i], g.cover[i], g.shade[i]);
    s
}
