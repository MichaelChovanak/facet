//! Water on the Ground: where it runs, where it pools, and how wet each
//! Column is (Ground R5 to R10).
//!
//! [`Routing::new`] floods the map from its outlets (the Sea and the map
//! edge) up, lowest first (priority-flood). Every Column gets a water
//! `level`: its ground height, or the rim of the basin it sits in, so
//! pooled water is flat. The order Columns were reached in, reversed, runs
//! from the highest water downhill: each pass that carries something
//! downstream (runoff, sediment) walks it once. A Column hands what it
//! carries to the neighbours whose level is lower, in proportion to the
//! drop (Ground R6); a Stream or River, all of it down its steepest drop
//! (a channel keeps its water together); on the flat of a Lake, to the
//! Column it was flooded from, which leads to the Lake's outlet. Nothing
//! ever runs uphill.
//!
//! [`season`] is one Season of water: rain and inflow soak into a Column
//! up to its Layers' capacity, the rest runs on, and the soil dries by
//! `evaporation` scaled by Warmth.

use std::collections::{BinaryHeap, VecDeque};
use std::cmp::Reverse;

use crate::ground::{Ground, NEIGHBOURS, WaterKind};
use crate::tuning::Tuning;

/// Where water goes, for the current heights.
pub struct Routing {
    /// Water surface: the ground, or the rim of its basin (m).
    pub level: Vec<f32>,
    /// Columns from the outlets up; reversed, highest water first.
    pub order: Vec<u32>,
    /// The Column each was flooded from (`NONE` for outlets).
    pub parent: Vec<u32>,
    /// Receivers, worked out once: Column `c`'s are `to[start[c]..start[c
    /// + 1]]` with `share`s summing to 1; `steep[c]` is the steepest one.
    start: Vec<u32>,
    to: Vec<u32>,
    share: Vec<f32>,
    steep: Vec<u32>,
    /// The Columns split for threads, each list highest water first. Water
    /// never leaves its drainage (the Columns linked by receivers), and each
    /// list holds whole drainages, so threads never touch each other's
    /// Columns, and each drainage is walked in the same order however many
    /// threads there are: the result is the same.
    groups: Vec<Vec<u32>>,
}

/// A slice that threads write at different indices (see `Routing::groups`).
#[derive(Clone, Copy)]
pub(crate) struct Cells<T>(*mut T);
unsafe impl<T: Send> Send for Cells<T> {}
unsafe impl<T: Send> Sync for Cells<T> {}

impl<T> Cells<T> {
    pub(crate) fn new(s: &mut [T]) -> Self {
        Self(s.as_mut_ptr())
    }

    /// # Safety
    /// `i` is in bounds and no other thread touches index `i` meanwhile.
    #[allow(clippy::mut_from_ref)]
    #[inline]
    pub(crate) unsafe fn at(&self, i: usize) -> &mut T {
        unsafe { &mut *self.0.add(i) }
    }
}

fn find(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

pub const NONE: u32 = u32::MAX;

/// f32 to a u32 with the same order (for the heap).
fn ordered(v: f32) -> u32 {
    let b = v.to_bits();
    if b & 0x8000_0000 != 0 { !b } else { b | 0x8000_0000 }
}

impl Routing {
    pub fn new(g: &Ground) -> Self {
        let len = g.len();
        let mut level = g.height.clone();
        let mut parent = vec![NONE; len];
        let mut done = vec![false; len];
        let mut order = Vec::with_capacity(len);
        // (Level and index in one key: one comparison per heap step.)
        let key = |l: f32, i: usize| Reverse((ordered(l) as u64) << 32 | i as u64);
        let mut heap: BinaryHeap<Reverse<u64>> = BinaryHeap::new();
        // Outlets: the map edge (water leaves) and the Sea.
        for i in 0..len {
            if g.is_edge(i) || g.height[i] < g.sea_level {
                if g.height[i] < g.sea_level {
                    level[i] = g.sea_level;
                }
                done[i] = true;
                heap.push(key(level[i], i));
            }
        }
        // Columns that drop into a basin are filled at the rim's level, in
        // the order they're reached (a queue, cheaper than the heap).
        let mut pit: VecDeque<u32> = VecDeque::new();
        loop {
            let c = if let Some(c) = pit.pop_front() {
                c as usize
            } else if let Some(Reverse(k)) = heap.pop() {
                (k & 0xffff_ffff) as usize
            } else {
                break;
            };
            order.push(c as u32);
            let lc = level[c];
            for (nb, _) in g.neighbours(c) {
                if done[nb] {
                    continue;
                }
                done[nb] = true;
                parent[nb] = c as u32;
                if g.height[nb] <= lc {
                    level[nb] = lc;
                    pit.push_back(nb as u32);
                } else {
                    heap.push(key(g.height[nb], nb));
                }
            }
        }
        let mut r = Self { level, order, parent, start: Vec::with_capacity(len + 1), to: Vec::with_capacity(len * 3), share: Vec::with_capacity(len * 3), steep: vec![NONE; len], groups: Vec::new() };
        r.link(g);
        r.group(g);
        r
    }

    /// Split the Columns into drainages and those among threads.
    fn group(&mut self, g: &Ground) {
        let len = g.len();
        let mut up: Vec<u32> = (0..len as u32).collect();
        for c in 0..len {
            for k in self.start[c]..self.start[c + 1] {
                let (a, b) = (find(&mut up, c as u32), find(&mut up, self.to[k as usize]));
                if a != b {
                    up[a.max(b) as usize] = a.min(b);
                }
            }
        }
        let mut size = vec![0u32; len];
        for c in 0..len {
            let root = find(&mut up, c as u32);
            up[c] = root;
            size[root as usize] += 1;
        }
        let threads = std::thread::available_parallelism().map_or(4, |t| t.get()).clamp(1, 16);
        let mut roots: Vec<u32> = (0..len as u32).filter(|&c| size[c as usize] > 0).collect();
        roots.sort_by_key(|&r| (std::cmp::Reverse(size[r as usize]), r));
        let mut load = vec![0u64; threads];
        let mut thread_of = vec![0u8; len];
        for r in roots {
            let k = (0..threads).min_by_key(|&k| (load[k], k)).unwrap();
            load[k] += size[r as usize] as u64;
            thread_of[r as usize] = k as u8;
        }
        self.groups = vec![Vec::new(); threads];
        for &c in self.order.iter().rev() {
            let k = thread_of[up[c as usize] as usize];
            self.groups[k as usize].push(c);
        }
    }

    /// Run `f(c)` on every Column, highest water first within each
    /// drainage, the drainages spread over threads. `f` may write Column
    /// `c` and its receivers, nothing else.
    pub(crate) fn downstream(&self, f: impl Fn(usize) + Sync) {
        std::thread::scope(|scope| {
            for group in &self.groups {
                let f = &f;
                scope.spawn(move || {
                    for &c in group {
                        f(c as usize);
                    }
                });
            }
        });
    }

    /// Work out every Column's receivers (see [`Routing::each`]).
    fn link(&mut self, g: &Ground) {
        let n = g.n;
        for c in 0..g.len() {
            self.start.push(self.to.len() as u32);
            let lc = self.level[c];
            let (x, z) = (c % n, c / n);
            let first = self.to.len();
            let mut sum = 0.0;
            let mut best = (NONE, 0.0f32);
            for &(dx, dz, d) in &NEIGHBOURS {
                let (nx, nz) = (x as isize + dx, z as isize + dz);
                if nx < 0 || nz < 0 || nx >= n as isize || nz >= n as isize {
                    continue;
                }
                let nb = nx as usize + nz as usize * n;
                let drop = lc - self.level[nb];
                if drop > 0.0 {
                    let w = drop / d;
                    self.to.push(nb as u32);
                    self.share.push(w);
                    sum += w;
                    if w > best.1 {
                        best = (nb as u32, w);
                    }
                }
            }
            if sum > 0.0 {
                for w in &mut self.share[first..] {
                    *w /= sum;
                }
                self.steep[c] = best.0;
            } else if self.parent[c] != NONE {
                self.to.push(self.parent[c]);
                self.share.push(1.0);
                self.steep[c] = self.parent[c];
            }
        }
        self.start.push(self.to.len() as u32);
    }

    /// Call `f(receiver, share)` for each Column `c` sends what it carries
    /// to: the neighbours whose level is lower, in proportion to the drop;
    /// for a `channel` (a Stream or River), only the steepest; on a
    /// Lake's flat, the Column it was flooded from. None for outlets that
    /// drain off the map or into the Sea.
    #[inline]
    pub fn each(&self, c: usize, channel: bool, mut f: impl FnMut(usize, f32)) {
        if channel {
            if self.steep[c] != NONE {
                f(self.steep[c] as usize, 1.0);
            }
            return;
        }
        let (a, b) = (self.start[c] as usize, self.start[c + 1] as usize);
        for k in a..b {
            f(self.to[k] as usize, self.share[k]);
        }
    }

    /// [`Routing::each`] into a list (reusing `out`).
    pub fn receivers(&self, _g: &Ground, c: usize, channel: bool, out: &mut Vec<(usize, f32)>) {
        out.clear();
        self.each(c, channel, |nb, w| out.push((nb, w)));
    }

    /// Is Column `c` under pooled water (a Lake or the Sea)?
    pub fn pooled(&self, g: &Ground, c: usize, tuning: &Tuning) -> bool {
        self.level[c] - g.height[c] > tuning.shaping.lake_min_depth || g.height[c] < g.sea_level
    }
}

/// Warmth's effect on evaporation: `evaporation` is given at 15 C.
fn warmth_factor(warmth: f32) -> f32 {
    (warmth / 15.0).max(0.0)
}

/// One Season of water (Ground R5, R6, R10): returns each Column's
/// outflow this Season (m3). `years` is the Season's length in Years.
pub fn season(g: &mut Ground, r: &Routing, tuning: &Tuning, years: f32, outflow: &mut Vec<f32>) {
    let len = g.len();
    let area = g.cell * g.cell;
    outflow.clear();
    outflow.resize(len, 0.0);
    let mut inflow = vec![0.0f32; len];
    let sh = &tuning.shaping;
    let (inflow_w, outflow_w, water_w) = (Cells::new(&mut inflow), Cells::new(outflow), Cells::new(&mut g.water));
    let (height, rain, stack, sea) = (&g.height, &g.rain, &g.stack, g.sea_level);
    r.downstream(|c| {
        if height[c] < sea {
            // The Sea takes what reaches it.
            return;
        }
        // SAFETY: `downstream` gives Column c and its receivers to one thread.
        unsafe {
            let cap: f32 = stack[c].layers().map(|(k, t)| t * sh.layers.get(k).capacity).sum();
            let arriving = rain[c] * years + *inflow_w.at(c) / area;
            let water = water_w.at(c);
            let w = *water + arriving;
            let excess = (w - cap).max(0.0);
            *water = w - excess;
            let out = excess * area;
            *outflow_w.at(c) = out;
            r.each(c, out >= sh.stream_threshold * years, |nb, share| *inflow_w.at(nb) += out * share);
        }
    });
    for c in 0..len {
        let dry = sh.evaporation * warmth_factor(g.warmth[c]) * years;
        g.water[c] = (g.water[c] - dry).max(0.0);
    }
}

/// Set each Column's water kind and level from its Flow and the Routing
/// (Ground R7, R8).
pub fn classify(g: &mut Ground, r: &Routing, tuning: &Tuning) {
    let sh = &tuning.shaping;
    for c in 0..g.len() {
        let kind = if g.height[c] < g.sea_level {
            WaterKind::Sea
        } else if r.level[c] - g.height[c] > sh.lake_min_depth {
            WaterKind::Lake
        } else if g.flow[c] >= sh.river_threshold {
            WaterKind::River
        } else if g.flow[c] >= sh.stream_threshold {
            WaterKind::Stream
        } else {
            WaterKind::None
        };
        g.water_kind[c] = kind;
        // (Shallow pooled water, too thin for a Lake, keeps its level: the
        // drawn water reaches the shore.)
        g.level[c] = r.level[c];
    }
}

/// Moisture (Ground R9): stored water over capacity, raised toward 1
/// near a River, Lake or Sea (fading to nothing at `shore_range`).
pub fn moisture(g: &mut Ground, tuning: &Tuning) {
    let n = g.n;
    let len = g.len();
    let range = tuning.shaping.shore_range;
    // Distance to water (m), two-pass chamfer.
    let mut dist = vec![f32::MAX; len];
    for c in 0..len {
        if g.water_kind[c].is_water() {
            dist[c] = 0.0;
        }
    }
    let (a, b) = (g.cell, g.cell * std::f32::consts::SQRT_2);
    for z in 0..n {
        for x in 0..n {
            let i = x + z * n;
            let mut d = dist[i];
            if x > 0 {
                d = d.min(dist[i - 1] + a);
            }
            if z > 0 {
                d = d.min(dist[i - n] + a);
                if x > 0 {
                    d = d.min(dist[i - n - 1] + b);
                }
                if x + 1 < n {
                    d = d.min(dist[i - n + 1] + b);
                }
            }
            dist[i] = d;
        }
    }
    for z in (0..n).rev() {
        for x in (0..n).rev() {
            let i = x + z * n;
            let mut d = dist[i];
            if x + 1 < n {
                d = d.min(dist[i + 1] + a);
            }
            if z + 1 < n {
                d = d.min(dist[i + n] + a);
                if x + 1 < n {
                    d = d.min(dist[i + n + 1] + b);
                }
                if x > 0 {
                    d = d.min(dist[i + n - 1] + b);
                }
            }
            dist[i] = d;
        }
    }
    for c in 0..len {
        let cap = g.capacity(c, tuning);
        let base = if cap > 1e-6 { (g.water[c] / cap).clamp(0.0, 1.0) } else { 0.0 };
        let shore = if range > 0.0 { (1.0 - dist[c] / range).max(0.0) } else if dist[c] == 0.0 { 1.0 } else { 0.0 };
        g.moisture[c] = base.max(shore);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};

    fn bowl() -> (Tuning, Ground) {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        // A bowl with its rim at 10 m, its floor at 5 m, the edge higher.
        let g = landform(&t, 1, -100.0, &|x, z| {
            let r = (x * x + z * z).sqrt();
            ((5.0 + r * 0.4).min(10.0) + if r > 20.0 { (r - 20.0) * 0.1 } else { 0.0 }, Surface::Soil)
        });
        (t, g)
    }

    #[test]
    fn a_basin_fills_flat_to_its_rim() {
        let (_, g) = bowl();
        let r = Routing::new(&g);
        let c = g.column_at(0.0, 0.0).unwrap();
        assert!(r.level[c] > g.height[c] + 1.0);
        let rim = r.level[c];
        let near = g.column_at(4.0, 2.0).unwrap();
        assert_eq!(r.level[near], rim);
    }

    #[test]
    fn every_column_drains_to_an_outlet_without_climbing() {
        let (_, g) = bowl();
        let r = Routing::new(&g);
        let mut recv = Vec::new();
        for c in 0..g.len() {
            r.receivers(&g, c, false, &mut recv);
            for &(nb, _) in &recv {
                assert!(r.level[nb] <= r.level[c]);
            }
            if recv.is_empty() {
                assert!(g.is_edge(c) || g.height[c] < g.sea_level, "column {c} has nowhere to go");
            }
        }
    }

    #[test]
    fn runoff_gathers_downhill_and_leaves_bare_rock_dry() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        t.landform.soil_slope_limit = 1.0;
        let mut g = landform(&t, 1, -100.0, &|x, _| (x * 0.1 + 20.0, Surface::Soil));
        let r = Routing::new(&g);
        let mut out = Vec::new();
        season(&mut g, &r, &t, 0.25, &mut out);
        let hi = g.index(g.n - 2, g.n / 2);
        let lo = g.index(1, g.n / 2);
        assert!(out[lo] > out[hi] * 10.0, "downhill {} uphill {}", out[lo], out[hi]);
        moisture(&mut g, &t);
        assert_eq!(g.moisture[g.index(5, 5)], 0.0);
    }
}
