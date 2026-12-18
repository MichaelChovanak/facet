//! Sparse records for decomposing material. The terrain itself owns the
//! solids, including collision and carving. Only deposits made by this stand
//! age. Never restore terrain a player has edited since the last update.
mod water;
use super::{Tissue, VOXEL, soil, world};
use bevy::prelude::*;
use facet::{Terrain, field::quantize, mat};
use std::collections::HashMap;

// Spare ground swatches in this demo for fresh and decomposing leaves.
pub(in crate::jungle) const MULCH: u8 = mat::GRASS_TINT;
pub(super) const CEILING: i32 = 8;
const NIGHTS: f32 = 8.;
type Sample = (i8, u8);

#[derive(Default)]
pub(super) struct Bed {
    layers: HashMap<IVec2, Layer>,
    pub water: water::Water,
    logs: Vec<Log>,
}

struct Layer {
    base: IVec3,
    // Heights in grid units. The permanent fraction stays behind as humus.
    ground: f32,
    compact: f32,
    loose: f32,
    age: f32,
    original: Vec<Sample>,
    written: Vec<Sample>,
}

struct Log {
    age: f32,
    next_sink: f32,
    // Field behind the wood. Litter paints this value while the wood
    // remains solid, so lowering the log reveals today's bed.
    sites: Tissue,
}

impl Layer {
    fn intact(&self, terrain: &Terrain) -> bool {
        self.written.iter().enumerate().all(|(i, &v)| {
            terrain.sample(self.base + IVec3::Y * i as i32)
                .is_some_and(|s| s == v || (s.0 > 0 && s.1 == mat::WOOD))
        })
    }

    fn surface(&self) -> f32 { self.ground + self.compact + self.loose }

    fn paint(&mut self, terrain: &mut Terrain, logs: &mut [Log], height: f32, material: u8, decaying: bool) {
        let depth = height - self.ground;
        let material = if material == mat::LITTER {
            // Larger folds catch light. At the thinning edge mix the fresh
            // brown with the underlying forest bed in irregular patches.
            let p = world(self.base);
            let mottling = (p.x * 2.9 + p.z * 1.4).sin() + (p.z * 4.2 - p.x * 1.7).cos()
                + 0.65 * (p.x * 7.4 + p.z * 3.9).sin();
            if depth < 0.14 - 0.08 * mottling { mat::HUMUS }
            else if depth < 0.64 - 0.19 * mottling { MULCH + 3 }
            else if mottling + depth.min(2.) * 0.46 > 1.42 { MULCH + 1 }
            else if mottling + depth.min(2.) * 0.4 < -0.12 { MULCH + 2 }
            else { mat::LITTER }
        } else { material };
        let height = height - self.base.y as f32;
        let top = height.ceil() as usize;
        while self.original.len() <= top {
            let g = self.base + IVec3::Y * self.original.len() as i32;
            let Some(mut v) = terrain.sample(g) else { return };
            if v.0 > 0 && v.1 == mat::WOOD {
                v = logs.iter().find_map(|log| log.sites.get(&g).copied()).unwrap_or((-64, 0));
            }
            if v.0 > 0 && !self.original.is_empty() { break; }
            self.original.push(v);
            self.written.push(v);
        }
        // Include the first air sample: it places the interpolated surface
        // between grid layers, so a shallow heap can be less than 25 cm tall.
        for (i, last) in self.written.iter_mut().enumerate() {
            let mut next = self.original[i];
            if i <= top && height + self.base.y as f32 > self.ground + 0.003 {
                let q = quantize(height - i as f32);
                if q > 0 { next = (q, material); }
                else { next.0 = next.0.max(q); }
            }
            let g = self.base + IVec3::Y * i as i32;
            // A brush can cut only part of a column, even just its air
            // samples. Decay may lower what remains, never fill the cut.
            let Some(actual) = terrain.sample(g) else { continue };
            if actual.0 > 0 && actual.1 == mat::WOOD {
                if let Some(hidden) = logs.iter_mut().find_map(|log| log.sites.get_mut(&g)) {
                    if decaying { next.0 = next.0.min(hidden.0); }
                    *hidden = next;
                }
                *last = next;
                continue;
            }
            if decaying {
                *last = actual;
                if actual.0 > 0 && !mat::is_ground(actual.1) { continue; }
                if actual.0 < next.0 {
                    next.0 = actual.0;
                    if actual.0 <= 0 { next.1 = actual.1; }
                }
            }
            if next != *last {
                terrain.set_sample(g, next.0, next.1);
                *last = next;
            }
        }
    }
}

impl Bed {
    pub fn covered(&self, site: IVec2) -> bool {
        self.layers.get(&site).is_some_and(|layer| layer.loose > 0.1)
    }

    // The moving heap may advance or recede during a slide. Account for
    // the final depth just once, as the flow comes to rest.
    pub fn cover(&mut self, terrain: &mut Terrain, xz: IVec2, depth: f32, settled: bool) {
        let layer = match self.layers.entry(xz) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                if depth < 0.01 { return; }
                let Some((base, height)) = soil(terrain, IVec3::new(xz.x, 0, xz.y)) else { return };
                entry.insert(Layer {
                    base, ground: height / VOXEL, compact: 0., loose: 0., age: 0.,
                    original: vec![], written: vec![],
                })
            }
        };
        if !layer.intact(terrain) { return; }
        let height = layer.surface() + depth;
        layer.paint(terrain, &mut self.logs, height, mat::LITTER, false);
        if settled && depth > 0.003 {
            layer.compact += 0.18 * depth;
            layer.loose += 0.82 * depth;
            layer.age = 0.;
        }
    }

    // Soft litter cannot hold a log up after the canopy has gone.
    pub fn support(&self, terrain: &Terrain, g: IVec3) -> Option<f32> {
        if let Some(layer) = self.layers.get(&g.xz()) && layer.intact(terrain) {
            return Some(layer.ground * VOXEL);
        }
        soil(terrain, g).map(|p| p.1)
    }

    pub fn bury(&mut self, terrain: &mut Terrain, wood: Tissue) {
        // The log displaces only the cells it occupies. Leave the rest of
        // each pile in place, including the cap of leaves above the branch.
        let mut sites = Tissue::new();
        for (g, (q, m)) in wood {
            let covered = self.layers.get(&g.xz()).is_some_and(|layer| g.y > layer.base.y);
            if let Some(old) = terrain.sample(g) && (old.0 <= 0 || (covered && mat::is_ground(old.1))) {
                sites.insert(g, old);
                terrain.set_sample(g, q, m);
            }
        }
        if !sites.is_empty() { self.logs.push(Log { age: 0., next_sink: 4., sites }); }
    }

    pub fn recharge(&mut self, terrain: &Terrain, plants: &[super::Specimen], sky: &super::Sky, seed: u32) {
        self.water.advance(terrain, plants, sky, &self.layers, &self.logs, seed);
    }

    pub fn night(&mut self, terrain: &mut Terrain, eye: Vec3) {
        self.layers.retain(|_, layer| {
            if layer.loose == 0. { return false; }
            if !layer.intact(terrain) {
                let Some((_, h)) = soil(terrain, layer.base) else { return false };
                let remaining = h / VOXEL - layer.ground;
                if remaining <= 0. { return false; }
                let fraction = (remaining / (layer.loose + layer.compact)).min(1.);
                layer.loose *= fraction;
                layer.compact *= fraction;
            }
            let rate = self.water.decay(layer.base.xz(), 0);
            layer.age += rate;
            layer.loose *= 0.76_f32.powf(rate);
            let material = if layer.age < 3. { mat::LITTER }
                else if layer.age < NIGHTS { MULCH }
                else { layer.loose = 0.; mat::HUMUS };
            layer.paint(terrain, &mut self.logs, layer.surface(), material, true);
            layer.age < NIGHTS
        });

        // Decay progresses from the damp underside. Each two nights the
        // remaining log sinks one sample. Only move wood still present,
        // preserving saw cuts and excavations. Compact it into humus at soil.
        self.logs.retain_mut(|log| {
            log.sites.retain(|g,_| terrain.sample(*g).is_some_and(|(q,m)| q > 0 && m == mat::WOOD));
            if log.sites.is_empty() { return false; }
            let total: f64 = log.sites.keys().map(|g| self.water.decay(g.xz(), 1) as f64).sum();
            log.age += (total / log.sites.len() as f64) as f32;
            if log.age < log.next_sink { return true; }
            if log.sites.keys().any(|&g| {
                let p = world(g - IVec3::Y);
                p.xz().distance(eye.xz()) < 0.57 && (p.y - eye.y).abs() < 2.
            }) { return true; }
            log.next_sink = log.age + 2.;
            let mut sinking = vec![];
            for (g, air) in log.sites.drain() {
                if let Some((q, mat::WOOD)) = terrain.sample(g) && q > 0 {
                    terrain.set_sample(g, air.0, air.1);
                    sinking.push((g - IVec3::Y, q));
                }
            }
            for (g, q) in sinking {
                let Some(below) = terrain.sample(g) else { continue };
                let covered = self.layers.get(&g.xz()).is_some_and(|layer| g.y > layer.base.y);
                if below.0 <= 0 || (covered && mat::is_ground(below.1)) {
                    log.sites.insert(g, below);
                    terrain.set_sample(g, q, mat::WOOD);
                } else if mat::is_ground(below.1) && !self.layers.contains_key(&g.xz()) {
                    terrain.set_sample(g, below.0, mat::HUMUS);
                }
            }
            !log.sites.is_empty()
        });
    }
}
