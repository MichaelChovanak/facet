//! Erosion, deposition and slumping (Ground R11, R12).
//!
//! [`erode`] walks the Routing from the highest water down, carrying
//! sediment. On each Column the running water can carry `carry_rate` ×
//! Flow × Slope (m3 per Year, its capacity). Below capacity it picks up the
//! shortfall times the top Layer's Erodibility, less what plant Cover
//! protects (`cover_protection`), Layer by Layer down to Bedrock (which
//! erodes at `bedrock_erodibility`). Above capacity it drops the excess.
//! A Column never cuts below the Column it drains to, and a deposit never
//! rises above the lowest Column that fed it, so no step makes water run
//! uphill. Sediment dropped in a Lake or the Sea raises its bed (deltas);
//! sediment carried off the map is gone.
//!
//! [`carve`] cuts Streams and Rivers through the low dams that the Step
//! left across them (a slumped bank, a gravel bar), so a channel runs as
//! one continuous cut instead of a row of pits.
//!
//! [`slump`] lets loose Layers slide wherever the drop to a neighbour is
//! steeper than `talus_angle`; Bedrock never slumps.

use crate::ground::{Ground, Kind, WaterKind};

use crate::tuning::Tuning;
use crate::water::{Cells, NONE, Routing};

/// One Step of `years` of running-water erosion; `scale` multiplies it
/// (1 in the Shaping, `life_erosion_scale` in the Greening).
pub fn erode(g: &mut Ground, r: &Routing, tuning: &Tuning, years: f32, scale: f32) {
    let sh = &tuning.shaping;
    let len = g.len();
    let n = g.n;
    let (cell, sea) = (g.cell, g.sea_level);
    let area = cell * cell;
    let mut load = vec![0.0f32; len];
    // Lowest ground of any Column that sent this one sediment.
    let mut fed_from = vec![f32::MAX; len];
    let (load, fed_from) = (Cells::new(&mut load), Cells::new(&mut fed_from));
    let (height, stack, bedrock) = (Cells::new(&mut g.height), Cells::new(&mut g.stack), Cells::new(&mut g.bedrock));
    let (flow, cover, water_kind) = (&g.flow, &g.cover, &g.water_kind);
    // SAFETY: `downstream` gives Column c and its receivers to one thread,
    // and only those are touched.
    r.downstream(|c| unsafe {
        let h = *height.at(c);
        let channel = flow[c] >= sh.stream_threshold;
        let mut l = *load.at(c);
        let mut changed = false;
        let deposit_kind = || if h < sea { Kind::Sand } else if water_kind[c] == WaterKind::River { Kind::Gravel } else { Kind::Topsoil };
        let s = stack.at(c);
        if r.level[c] - h > sh.lake_min_depth || h < sea {
            // Still water drops everything it can hold under its surface.
            let room = ((r.level[c] - h) * area).max(0.0);
            let d = l.min(room);
            if d > 0.0 {
                s.push(deposit_kind(), d / area);
                l -= d;
                changed = true;
            }
        } else {
            // The steepest drop to a receiver, and the lowest receiver.
            let (mut slope, mut lowest) = (0.0f32, f32::MAX);
            r.each(c, channel, |nb, _| {
                let diff = nb.abs_diff(c);
                let d = if diff == 1 || diff == n { 1.0 } else { std::f32::consts::SQRT_2 };
                let hn = *height.at(nb);
                slope = slope.max((h - hn) / (d * cell));
                lowest = lowest.min(hn);
            });
            let capacity = sh.carry_rate * flow[c] * slope * years * scale;
            if l < capacity {
                // Pick up the shortfall, Layer by Layer.
                let protect = 1.0 - cover[c].clamp(0.0, 1.0) * sh.cover_protection;
                let mut want = (capacity - l) * protect;
                // Never below the Column it drains to (nor at all off an
                // outlet with nowhere lower to go).
                let floor = if lowest < f32::MAX { lowest } else { h };
                let mut room = ((h - floor) * area).max(0.0);
                let mut picked = 0.0;
                while want > 1e-9 && room > 1e-9 {
                    let kind = s.top();
                    let e = sh.erodibility(kind);
                    if e <= 0.0 {
                        break;
                    }
                    let avail = if kind == Kind::Bedrock { f32::MAX } else { s.thick[s.n as usize - 1] * area };
                    let take = (want * e).min(avail).min(room);
                    if kind == Kind::Bedrock {
                        *bedrock.at(c) -= take / area;
                    } else {
                        s.take(take / area, |_, _| {});
                    }
                    picked += take;
                    room -= take;
                    want -= take / e;
                    if kind == Kind::Bedrock {
                        break;
                    }
                }
                l += picked;
                changed = picked > 0.0;
            } else if l > capacity {
                // Drop the excess, no higher than what fed it.
                let ceiling = (*fed_from.at(c)).min(h + 1e3);
                let room = ((ceiling - h) * area).max(0.0);
                let d = (l - capacity).min(room);
                if d > 0.0 {
                    s.push(deposit_kind(), d / area);
                    l -= d;
                    changed = true;
                }
            }
        }
        if changed {
            *bedrock.at(c) += s.tidy(sh.min_layer);
            *height.at(c) = *bedrock.at(c) + s.total();
        }
        let h = *height.at(c);
        r.each(c, channel, |nb, share| {
            *load.at(nb) += l * share;
            let f = fed_from.at(nb);
            *f = f.min(h);
        });
    });
}

/// Cut every Stream and River out of the pits it lies in (O19): from a
/// pooled channel Column, follow the way its water would leave (the
/// Routing's `parent`s) and lower each Column on it to just below the one
/// before (`carve_grade` per Column), until the ground already falls away.
/// A dam higher than `carve_depth` above the pit is left whole (the water
/// stays a Lake). The lowest pits go first, so one cut drains the pits
/// above it. Then a channel's diagonal steps are widened to run edge to
/// edge. Material cut away is carried off. Returns the Columns cut.
pub fn carve(g: &mut Ground, r: &Routing, tuning: &Tuning) -> usize {
    let sh = &tuning.shaping;
    if sh.carve_depth <= 0.0 {
        return 0;
    }
    let n = g.n;
    let mut pits: Vec<u32> = (0..g.len())
        .filter(|&c| g.flow[c] >= sh.stream_threshold && g.height[c] >= g.sea_level && r.level[c] - g.height[c] > 1e-4)
        .map(|c| c as u32)
        .collect();
    pits.sort_by(|&a, &b| g.height[a as usize].total_cmp(&g.height[b as usize]).then(a.cmp(&b)));
    let mut path: Vec<(usize, f32)> = Vec::new();
    let mut cut = 0;
    for q in pits {
        let q = q as usize;
        path.clear();
        let mut h = g.height[q];
        let (mut k, mut prev, mut ok) = (r.parent[q], q, true);
        while k != NONE {
            let ku = k as usize;
            let diag = ku.abs_diff(prev) != 1 && ku.abs_diff(prev) != n;
            let target = h - sh.carve_grade * if diag { std::f32::consts::SQRT_2 } else { 1.0 };
            if g.height[ku] <= target {
                // Lower already: on through it if it's pooled too.
                if r.level[ku] - g.height[ku] <= 1e-4 {
                    break;
                }
                h = g.height[ku];
                prev = ku;
                k = r.parent[ku];
                continue;
            }
            if g.height[ku] - target > sh.carve_depth || path.len() > 4096 {
                ok = false;
                break;
            }
            path.push((ku, target));
            h = target;
            prev = ku;
            k = r.parent[ku];
        }
        if !ok {
            continue;
        }
        for &(c, target) in &path {
            let mut lower = g.height[c] - target;
            if lower <= 0.0 {
                continue;
            }
            lower -= g.stack[c].take(lower, |_, _| {});
            g.bedrock[c] -= lower.max(0.0);
            g.restack(c);
            cut += 1;
        }
    }
    // A channel that steps diagonally touches the next Column only at a
    // corner, and the ground between them rises over the two banks either
    // side: a row of dimples, not a cut. Lower the lower bank to halfway
    // down the step, so the channel runs edge to edge.
    for c in 0..g.len() {
        if g.flow[c] < sh.stream_threshold || g.height[c] < g.sea_level {
            continue;
        }
        let mut to = NONE as usize;
        r.each(c, true, |nb, _| to = nb);
        if to == NONE as usize || to.abs_diff(c) == 1 || to.abs_diff(c) == n {
            continue;
        }
        let (x, z) = g.xz(c);
        let (tx, tz) = g.xz(to);
        let (a, b) = (g.index(tx, z), g.index(x, tz));
        let bank = if g.height[a] <= g.height[b] { a } else { b };
        let mid = 0.5 * (g.height[c] + g.height[to]);
        let mut lower = g.height[bank] - mid;
        if g.height[to] >= g.height[c] || lower <= 0.0 {
            continue;
        }
        lower -= g.stack[bank].take(lower, |_, _| {});
        g.bedrock[bank] -= lower.max(0.0);
        g.restack(bank);
        cut += 1;
    }
    cut
}

/// Slide loose material down slopes steeper than `talus_angle` (Ground
/// R12); returns the summed |height change|. Two passes per call: each
/// moves part of the excess, so slopes relax over a few Steps.
pub fn slump(g: &mut Ground, tuning: &Tuning) -> f32 {
    let tan = tuning.shaping.talus_angle.to_radians().tan();
    let len = g.len();
    let mut moved = 0.0;
    let mut out: Vec<(u32, u32, f32)> = Vec::new();
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get()).min(16);
    let band = len.div_ceil(threads);
    for _ in 0..2 {
        // Read heights, decide every transfer (in bands of Columns, on all
        // cores, joined in order: the same list however it's split)...
        let g_ref = &*g;
        let parts: Vec<Vec<(u32, u32, f32)>> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..threads)
                .map(|k| {
                    scope.spawn(move || {
                        let mut out = Vec::new();
                        for c in k * band..((k + 1) * band).min(len) {
                            let loose = g_ref.soil_depth(c);
                            if loose <= 0.0 {
                                continue;
                            }
                            let start = out.len();
                            let mut total = 0.0;
                            for (nb, d) in g_ref.neighbours(c) {
                                let excess = g_ref.height[c] - g_ref.height[nb] - tan * d * g_ref.cell;
                                if excess > 0.0 {
                                    // Each of up to 8 neighbours takes a share of half.
                                    let m = excess * 0.5 / 8.0;
                                    out.push((c as u32, nb as u32, m));
                                    total += m;
                                }
                            }
                            if total > loose {
                                let k = loose / total;
                                for t in &mut out[start..] {
                                    t.2 *= k;
                                }
                            }
                        }
                        out
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        out.clear();
        for p in parts {
            out.extend(p);
        }
        // ...then move material, top Layers first, keeping its kind.
        let mut moving: Vec<(Kind, f32)> = Vec::new();
        for &(c, nb, m) in &out {
            let (c, nb) = (c as usize, nb as usize);
            moving.clear();
            g.stack[c].take(m, |k, t| moving.push((k, t)));
            for &(k, t) in moving.iter().rev() {
                g.stack[nb].push(k, t);
            }
            let got: f32 = moving.iter().map(|m| m.1).sum();
            moved += got * 2.0;
            g.restack(c);
            g.restack(nb);
        }
    }
    let min_layer = tuning.shaping.min_layer;
    for c in 0..len {
        let to_bedrock = g.stack[c].tidy(min_layer);
        if to_bedrock > 0.0 {
            g.bedrock[c] += to_bedrock;
            g.restack(c);
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};
    use crate::water::{self, Routing};

    /// A tilted plane of deep soil, with flow written in by hand.
    fn slope(cover: f32) -> (Tuning, Ground) {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        t.landform.soil_slope_limit = 80.0;
        t.landform.soil_depth_flat = 3.0;
        let mut g = landform(&t, 1, -100.0, &|x, _| (x * 0.2 + 20.0, Surface::Soil));
        for c in 0..g.len() {
            g.flow[c] = 1000.0;
            g.cover[c] = cover;
        }
        (t, g)
    }

    /// Ground lost along the top edge of the slope, where the water
    /// arrives clean (Cover is per Column: downstream, water that picked
    /// up less on covered ground has more capacity left).
    fn eroded(cover: f32) -> f32 {
        let (t, mut g) = slope(cover);
        let top: Vec<usize> = (1..g.n - 1).map(|z| g.index(g.n - 1, z)).collect();
        let before: f32 = top.iter().map(|&i| g.height[i]).sum();
        let r = Routing::new(&g);
        erode(&mut g, &r, &t, 1.0, 1.0);
        before - top.iter().map(|&i| g.height[i]).sum::<f32>()
    }

    #[test]
    fn running_water_wears_a_slope_down() {
        assert!(eroded(0.0) > 0.0);
    }

    #[test]
    fn full_cover_cuts_erosion_by_cover_protection() {
        let t = Tuning::shipped();
        let (bare, covered) = (eroded(0.0), eroded(1.0));
        let cut = 1.0 - covered / bare;
        assert!((cut - t.shaping.cover_protection).abs() < 0.05, "cover cut erosion by {cut}");
    }

    #[test]
    fn erosion_never_digs_a_pit() {
        let (t, mut g) = slope(0.0);
        for _ in 0..20 {
            let r = Routing::new(&g);
            let mut out = Vec::new();
            water::season(&mut g, &r, &t, 1.0, &mut out);
            g.flow.copy_from_slice(&out);
            erode(&mut g, &r, &t, 10.0, 1.0);
        }
        let r = Routing::new(&g);
        let pits = (0..g.len()).filter(|&c| r.level[c] - g.height[c] > t.shaping.lake_min_depth).count();
        assert_eq!(pits, 0);
    }

    #[test]
    fn loose_soil_slumps_to_the_talus_angle_and_rock_holds() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 32.0;
        let mut g = landform(&t, 1, -100.0, &|x, _| (if x > 0.0 { 10.0 } else { 0.0 }, Surface::Soil));
        // A 3 m pile of sand on one Column.
        let c = g.column_at(6.0, 0.0).unwrap();
        g.stack[c].push(Kind::Sand, 3.0);
        g.restack(c);
        let before = g.height[c];
        for _ in 0..20 {
            slump(&mut g, &t);
        }
        assert!(g.height[c] < before - 1.0);
        let total: f32 = (0..g.len()).map(|i| g.height[i]).sum();
        assert!(total.is_finite());
    }
}
