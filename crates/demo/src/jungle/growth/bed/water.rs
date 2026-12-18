//! Daily water balance on the jungle's 25 cm columns. All water quantities
//! are millimetres over one column. A store keeps its water between nights,
//! even as the material changes. Excess reaches lower layers or runs downhill.
use super::{Layer, Log};
use super::super::{Life, Sky, Specimen, VOXEL, soil};
use bevy::prelude::*;
use facet::{Terrain, living::ecosystem::{Tuning, tuning::Layers}, mat};
use std::collections::HashMap;

// The walkable bed plus a margin for the catchments around its edges.
const SIDE: usize = 256;


fn index(side: usize, g: IVec2) -> Option<usize> {
    let p = g + side as i32/2;
    (p.min_element() >= 0 && p.max_element() < side as i32).then(|| (p.x + p.y * side as i32) as usize)
}

fn point(side: usize, i: usize) -> IVec2 {
    IVec2::new((i % side) as i32, (i / side) as i32) - side as i32/2
}

#[derive(Clone, Copy, Default)]
struct Medium {
    capacity: f32,
    absorption: f32, // maximum intake per night
    drying: f32,    // atmospheric loss per exposed day
}

impl Medium {
    fn material(m: u8, layers: &Layers) -> Self {
        let (fraction, absorption, drying) = match m {
            mat::HUMUS => (layers.humus.capacity, 24., 2.3),
            mat::SOIL => (layers.topsoil.capacity, 12., 3.6),
            mat::BARE_SOIL => (layers.topsoil.capacity, 7., 5.2),
            mat::SUBSOIL => (layers.subsoil.capacity, 5., 3.),
            mat::SAND => (layers.sand.capacity, 15., 6.),
            mat::GRAVEL => (layers.gravel.capacity, 9., 6.),
            mat::WOOD => (0.28, 4., 1.5),
            super::MULCH => ((layers.humus.capacity + layers.litter.capacity)*0.5, 16., 2.8),
            m if m == mat::LITTER || mat::is_grass_tint(m) => (layers.litter.capacity, 20., 4.8),
            _ => return Self::default(), // rock and air
        };
        Self { capacity: fraction * VOXEL * 1000., absorption, drying }
    }

    fn depth(mut self, depth: f32) -> Self {
        self.capacity *= depth;
        self
    }

    // If a layer shrinks, even its previously held water must fit.
    fn soak(self, stored: &mut f32, incoming: f32) -> f32 {
        let available = (self.capacity - *stored).max(0.);
        let added = incoming.min(available).min(self.absorption);
        let released = (*stored - self.capacity).max(0.);
        *stored += added - released;
        incoming - added + released
    }
}

#[derive(Clone, Copy, Default)]
struct Column {
    height: f32,
    ground: u8,
    stores: [f32; 3],  // leaves, wood, soil
    capacity: [f32; 3],
    incoming: f32,
    runon: f32,
    demand: f32,
    wood: u16,
    valid: bool,
}

pub(in crate::jungle::growth) struct Water {
    layers: Layers,
    columns: Vec<Column>,
    side: usize,
    night: u32,
    rain: Option<f32>,
    mist: f32,
    last_rain: f32,
}

impl Default for Water {
    fn default() -> Self {
        let override_mm = |name| crate::args::arg::<f32>(name).filter(|v| v.is_finite() && *v >= 0.);
        Self {
            layers: Tuning::shipped().shaping.layers,
            columns: vec![], side: SIDE, night: 0, last_rain: 0.,
            rain: override_mm("--jungle-rain"), mist: override_mm("--jungle-mist").unwrap_or(2.5),
        }
    }
}

impl Water {
    pub fn island(&mut self) { self.side = SIDE * 2; }

    fn sample(&self, pos: IVec2) -> Option<&Column> {
        self.columns.get(index(self.side, pos)?).filter(|c| c.valid)
    }

    // A root cares about accessible water, not just saturation. A full
    // gravel pocket holds less water than a half-full patch of humus.
    pub fn supply(&self, pos: IVec2, m: u8) -> f32 {
        let profile = Medium::material(m, &self.layers);
        if profile.capacity == 0. { return 0.; }
        let stored = self.sample(pos).map_or(0.8 * profile.capacity, |c| {
            c.stores[2] + 0.18 * c.stores[0] + 0.08 * c.stores[1]
        });
        (stored / (self.layers.topsoil.capacity * VOXEL * 1000.).max(1.)).clamp(0., 1.)
    }

    // Damp substrates sustain the normal demo decay speed. Drying slows
    // it down. A layer in contact with moist soil also benefits from it.
    pub(super) fn decay(&self, pos: IVec2, store: usize) -> f32 {
        let Some(c) = self.sample(pos) else { return 1. };
        let wet = c.stores[store] / c.capacity[store].max(1.);
        let soil = c.stores[2] / c.capacity[2].max(1.);
        0.20 + 0.80 * (wet * 2. + soil * 1.25).min(1.)
    }

    pub fn weather(&self) -> String {
        if self.night == 0 { return "Initial moisture".into(); }
        format!("Last night    Mist {:.1} mm   Rain {:.1} mm", self.mist, self.last_rain)
    }

    pub fn describe(&self, g: IVec3, material: u8) -> String {
        let kind = match material {
            mat::HUMUS => "Humus", mat::STONE => "Rock", mat::GRAVEL => "Gravel",
            mat::WOOD => "Deadwood", mat::BARE_SOIL => "Bare soil", super::MULCH => "Mulch",
            m if m == mat::LITTER || mat::is_grass_tint(m) => "Litter",
            _ => "Soil",
        };
        let medium = Medium::material(material, &self.layers);
        let (held, cap, runon) = self.sample(g.xz()).map_or((0.8*medium.capacity,medium.capacity,0.), |c| {
            (c.stores.iter().sum(), c.capacity.iter().sum(), c.runon)
        });
        format!("{kind}    Column water {held:.0} / {cap:.0} mm    Runoff received {runon:.1} mm")
    }

    pub(super) fn advance(&mut self, terrain: &Terrain, plants: &[Specimen], sky: &Sky,
        layers: &HashMap<IVec2, Layer>, logs: &[Log], seed: u32) {
        // Periodic showers with a seed-dependent phase. Mist reaches the
        // ground every night, even between storms.
        self.last_rain = self.rain.unwrap_or_else(|| {
            [0., 0., 16., 0., 6., 0., 25.][(self.night.wrapping_add(seed) % 7) as usize]
        });
        self.night += 1;
        self.columns.resize(self.side * self.side, Column::default());
        let mut order = Vec::with_capacity(self.columns.len());
        for (i, c) in self.columns.iter_mut().enumerate() {
            let pos = point(self.side, i);
            let layer = layers.get(&pos);
            let Some((base, h)) = soil(terrain, IVec3::new(pos.x, 0, pos.y)) else {
                *c = Column::default();
                continue;
            };
            let material = layer.and_then(|l| l.original.first().map(|v| v.1))
                .unwrap_or_else(|| terrain.sample(base).unwrap().1);
            if !c.valid { c.stores[2] = 0.80 * Medium::material(material, &self.layers).capacity; }
            c.valid = true;
            c.height = h;
            c.ground = material;
            c.incoming = 0.;
            c.demand = 0.;
            c.wood = 0;
            order.push(i);
        }
        for log in logs {
            for g in log.sites.keys() {
                if let Some(i) = index(self.side, g.xz()) && terrain.sample(*g).is_some_and(|(q,m)| q > 0 && m == mat::WOOD) {
                    self.columns[i].wood += 1;
                }
            }
        }
        for plant in plants {
            if !matches!(plant.life, Life::Rooted) || plant.cells.is_empty() { continue; }
            for probe in plant.probes() {
                if let Some(i) = index(self.side, probe.xz()) {
                    self.columns[i].demand += 0.4 + plant.leaf_area.min(16.) * 0.1;
                }
            }
        }
        // Visit each surface once from highest to lowest. Division among
        // downhill neighbors is proportional to fall, with no uphill cycles.
        order.sort_unstable_by(|&a,&b| self.columns[b].height.total_cmp(&self.columns[a].height).then(a.cmp(&b)));
        for i in order {
            let pos = point(self.side, i);
            let c = &mut self.columns[i];
            let litter = layers.get(&pos).map_or(Medium::default(), |l| {
                let m = if l.age >= 3. { super::MULCH } else { mat::LITTER };
                Medium::material(m, &self.layers).depth(l.loose + l.compact)
            });
            let media = [
                litter, Medium::material(mat::WOOD, &self.layers).depth(c.wood as f32),
                Medium::material(c.ground, &self.layers),
            ];
            c.capacity = media.map(|m| m.capacity);
            c.runon = c.incoming;
            let mut water = self.mist + self.last_rain + c.runon;
            let mut exposure = if sky.contains_key(&pos) { 0.58 } else { 1. };
            for (j, medium) in media.into_iter().enumerate() {
                if medium.capacity > 0. {
                    c.stores[j] = (c.stores[j] - medium.drying * exposure).max(0.);
                    exposure *= 0.32;
                }
                if j == 2 { c.stores[j] = (c.stores[j] - c.demand).max(0.); }
                water = medium.soak(&mut c.stores[j], water);
                if j < 2 {
                    let seepage = (c.stores[j] * 0.09).min(3.);
                    c.stores[j] -= seepage;
                    water += seepage;
                }
            }
            if water <= 0. { continue; }
            let height = c.height;
            let mut drops = [0.;4];
            let neighbors = [IVec2::X,IVec2::NEG_X,IVec2::Y,IVec2::NEG_Y].map(|d| index(self.side, pos + d));
            for (k, next) in neighbors.iter().enumerate() {
                if let Some(j) = *next && self.columns[j].valid {
                    drops[k] = (height - self.columns[j].height).max(0.);
                }
            }
            let sum: f32 = drops.iter().sum();
            if sum > 0. {
                for (k, next) in neighbors.into_iter().enumerate() {
                    if let Some(j) = next && drops[k] > 0. {
                        self.columns[j].incoming += water * drops[k] / sum;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::Bed;
    use facet::{MeshSettings, Palette, generate::Flat};
    use std::sync::Arc;

    fn flat() -> Terrain {
        let mut t = Terrain::new(Arc::new(Flat { height: 0.08 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        t.load_now(IVec3::ZERO, &Palette::default());
        t
    }

    #[test]
    fn absorption_limits_one_storm_capacity_limits_the_total() {
        let layers = Tuning::shipped().shaping.layers;
        for m in [mat::STONE, mat::SOIL, mat::LITTER, mat::GRAVEL, mat::HUMUS, mat::WOOD] {
            let medium = Medium::material(m, &layers);
            let mut held = 0.;
            let overflow = medium.soak(&mut held, 100.);
            assert_eq!(held, medium.absorption.min(medium.capacity));
            assert_eq!(held + overflow, 100.);
            for _ in 0..80 { medium.soak(&mut held, 60.); }
            assert_eq!(held, medium.capacity);
            let reduced = medium.depth(0.5);
            let released = reduced.soak(&mut held, 0.);
            assert_eq!(held, released);
        }
    }

    #[test]
    fn mist_on_rock_drains_to_the_four_soil_neighbors_once() {
        let mut t = flat();
        let ledge = IVec3::new(8,1,8);
        t.set_sample(ledge,55,mat::STONE);
        let mut b = Bed::default();
        b.water.mist = 4.;
        b.water.rain = Some(0.);
        b.recharge(&t, &[], &Sky::default(), 7);
        let rock = b.water.sample(ledge.xz()).unwrap();
        assert_eq!(rock.stores, [0.;3]);
        let ordinary = b.water.sample(IVec2::new(3,3)).unwrap();
        for d in [IVec2::X,IVec2::NEG_X,IVec2::Y,IVec2::NEG_Y] {
            let margin = b.water.sample(ledge.xz()+d).unwrap();
            assert!((margin.runon-1.).abs() < 1e-5);
            assert!((margin.stores[2]-ordinary.stores[2]-1.).abs() < 1e-5);
        }
    }

    #[test]
    fn water_persists_and_reaches_soil_through_litter_and_wood() {
        let g = IVec3::new(8,0,8);
        let mut t = flat();
        let mut b = Bed::default();
        b.cover(&mut t, g.xz(), 3., true);
        b.bury(&mut t, [(g+IVec3::Y,(80, mat::WOOD))].into_iter().collect());
        b.water.mist = 0.;
        b.water.rain = Some(25.);
        b.recharge(&t, &[], &Sky::default(), 7);
        let wet = *b.water.sample(g.xz()).unwrap();
        assert!(wet.stores[0] > 0. && wet.stores[1] > 0.);
        assert!(wet.stores[2] > 70.);
        b.water.rain = Some(0.);
        b.recharge(&t, &[], &Sky::default(), 7);
        let next = b.water.sample(g.xz()).unwrap();
        assert!(next.stores[0] < wet.stores[0] && next.stores[0] > 0.);
        assert!(next.stores.iter().zip(next.capacity).all(|(&w,cap)| w >= 0. && w <= cap));
    }

    #[test]
    fn a_dry_spell_slows_decomposition_and_reduces_root_supply() {
        let g = IVec3::new(8,0,8);
        let mut t = flat();
        let mut b = Bed::default();
        b.water.mist = 0.;
        b.water.rain = Some(0.);
        for _ in 0..24 { b.recharge(&t, &[], &Sky::default(), 7); }
        assert_eq!(b.water.supply(g.xz(), mat::SOIL), 0.);
        b.cover(&mut t, g.xz(), 2., true);
        b.recharge(&t, &[], &Sky::default(), 7);
        let dry = b.water.decay(g.xz(), 0);
        b.water.rain = Some(20.);
        b.recharge(&t, &[], &Sky::default(), 7);
        assert!(b.water.decay(g.xz(), 0) > dry);
        assert!(b.water.supply(g.xz(), mat::SOIL) > 0.);
    }
}
