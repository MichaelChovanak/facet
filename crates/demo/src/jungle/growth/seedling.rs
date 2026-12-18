//! Grow a seed into the parent's authored form. Distances run through
//! connected tissue, so a branch reaches a leaf before that leaf expands.
//! Share the growth order among seedlings of one form, never their wounds.
use super::{NEIGHBORS, Plant, Specimen, Tissue, world};
use bevy::prelude::*;
use facet::Terrain;
use std::sync::{Arc, OnceLock};

pub(super) struct Pattern {
    pub source: Plant,
    order: OnceLock<Order>,
}

struct Order {
    layers: Vec<Vec<(IVec3, (i8, u8))>>,
    air: Arc<Tissue>,
}

impl Pattern {
    pub fn new(source: Plant) -> Self {
        Self { source, order: OnceLock::new() }
    }

    fn order(&self) -> &Order {
        self.order.get_or_init(|| {
            let mut local = self.source.clone();
            local.min -= local.root;
            local.root = IVec3::ZERO;
            let template = Specimen::new(&local);
            let mut tissue = template.cells;
            let air = template.surface.air;
            let mut front: Vec<_> = tissue.keys().copied().filter(|g| g.y <= 0).collect();
            front.sort_unstable_by_key(|p| (p.y, p.z, p.x));
            let mut layers = Vec::new();
            while !front.is_empty() {
                let mut layer = Vec::new();
                let mut next = Vec::new();
                for g in front {
                    if let Some(cell) = tissue.remove(&g) {
                        layer.push((g, cell));
                        for d in NEIGHBORS {
                            if tissue.contains_key(&(g + d)) {
                                next.push(g + d);
                            }
                        }
                    }
                }
                if !layer.is_empty() {
                    layers.push(layer);
                }
                front = next;
            }
            Order { layers, air }
        })
    }
}

pub(super) struct Seedling {
    pub pattern: Arc<Pattern>,
    layer: usize,
    credit: f32,
}

impl Seedling {
    pub fn sprout(pattern: Arc<Pattern>, root: IVec3, terrain: &Terrain, eye: Vec3) -> Option<Specimen> {
        let mut plant = Specimen::pioneer(root);
        plant.species = pattern.source.species;
        plant.seed = false;
        plant.reserve = if plant.is_tree() { 2.3 } else { 0.85 };
        let mut shoot = Self { pattern, layer: 0, credit: 2. };
        if !shoot.advance(&mut plant, terrain, eye) {
            return None;
        }
        plant.juvenile = Some(shoot);
        Some(plant)
    }

    pub fn mature(&self) -> bool {
        self.layer >= self.pattern.order().layers.len()
    }

    pub fn advance(&mut self, p: &mut Specimen, terrain: &Terrain, eye: Vec3) -> bool {
        if self.layer > 0 {
            if p.water < 0.18 || p.hydration < 0.4 || p.buried >= 1. {
                return false;
            }
            // Stored nutrients fund the first woody leader before its leaves open.
            let light = if p.leaf_area == 0. { 1. } else { 0.4 + 0.6 * p.light };
            self.credit = (self.credit + 2.8 * light * p.water).min(3.9);
        }
        let order = self.pattern.order();
        let mut grew = false;
        while self.credit >= 1. && !self.mature() {
            let layer = &order.layers[self.layer];
            let cost = 0.025 + layer.len() as f32 * 0.00005;
            if p.reserve < cost + 0.06
                || layer.iter().any(|&(local, _)| {
                    let delta = world(p.root + local) - eye;
                    delta.xz().length() < 0.65 && delta.y.abs() < 2.
                })
            {
                break;
            }
            for &(local, cell) in layer {
                let g = p.root + local;
                if local.y > 0
                    && (!terrain.sample(g).is_some_and(|v| v.0 <= 0)
                        || !NEIGHBORS.iter().any(|d| p.cells.contains_key(&(g + d))))
                {
                    continue;
                }
                p.cells.insert(g, cell);
                let air = Arc::make_mut(&mut p.surface.air);
                for d in NEIGHBORS {
                    if let Some(&v) = order.air.get(&(local + d)) {
                        air.insert(g + d, v);
                    }
                }
            }
            p.surface.dirty = true;
            p.reserve -= cost;
            self.credit -= 1.;
            self.layer += 1;
            grew = true;
        }
        grew
    }
}
