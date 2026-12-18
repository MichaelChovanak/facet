//! Regrowing a Coral star. Trace its own stalk and bloom before the first
//! cut, so hand-planted and seed-grown flowers keep their different shapes.
//! The root rosette is never copied back over an injury.
use super::{Life, NEIGHBORS, SLIVER, Specimen, Tissue, world};
use bevy::prelude::*;
use facet::{Terrain, mat};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

pub(super) const CORAL_STAR: usize = 5;

// Bloom swatches also color fruit on palms. Those trees have a separate
// fruiting season and should never shed the fruit as individual petals.
pub(super) fn flowering(species: usize) -> bool {
    matches!(species, 2 | 5..=8 | 14 | 16 | 18 | 21 | 24 | 28)
}

pub(super) struct Flower {
    layers: Vec<Tissue>,
    air: Arc<Tissue>,
    collar: IVec3,
    bud: usize,
    next: usize,
    credit: f32,
}

impl Flower {
    fn trace(p: &Specimen) -> Option<Self> {
        // A seedling's first stem sample sits just above its soil anchor.
        let collar = p.root + IVec3::Y * i32::from(p.seed);
        let live = |g: &IVec3| p.cells.get(g).is_some_and(|&(q, m)| q > SLIVER && mat::is_foliage(m));
        if p.species != CORAL_STAR {
            // Multi-headed plants start all their flowers from the surviving
            // stem tips, without restoring a cut stem or a missing leaf.
            let collar = p
                .cells
                .keys()
                .filter(|g| g.y <= p.root.y && !mat::is_bloom(p.cells[g].1))
                .min_by_key(|&&g| (g.distance_squared(p.root), g.x, g.y, g.z))
                .copied()?;
            let tips: Tissue = p
                .cells
                .iter()
                .filter_map(|(&g, &cell)| {
                    (mat::is_bloom(cell.1)
                        && NEIGHBORS.iter().any(|d| p.cells.get(&(g + d)).is_some_and(|v| !mat::is_bloom(v.1))))
                    .then_some((g, cell))
                })
                .collect();
            if tips.is_empty() {
                return None;
            }
            return Some(Self::petals(p, collar, vec![], tips));
        }
        if !live(&collar) {
            return None;
        }
        let mut from = HashMap::from([(collar, collar)]);
        let mut queue = VecDeque::from([collar]);
        let center = loop {
            let g = queue.pop_front()?;
            if mat::is_bloom(p.cells[&g].1) {
                break g;
            }
            for d in NEIGHBORS {
                let n = g + d;
                if !from.contains_key(&n) && (live(&n) || p.cells.get(&n).is_some_and(|v| mat::is_bloom(v.1))) {
                    from.insert(n, g);
                    queue.push_back(n);
                }
            }
        };
        let mut layers = vec![];
        let mut g = center;
        while g != collar {
            g = from[&g];
            layers.push(Tissue::from([(g, p.cells[&g])]));
        }
        layers.reverse();
        Some(Self::petals(p, collar, layers, Tissue::from([(center, p.cells[&center])])))
    }

    fn petals(p: &Specimen, collar: IVec3, mut layers: Vec<Tissue>, mut front: Tissue) -> Self {
        let bud = layers.len();
        // A petal can curl down below the bud. Grow by distance through
        // connected flower tissue, so tips cannot appear ahead of their base.
        let mut seen: HashSet<_> = front.keys().copied().collect();
        while !front.is_empty() {
            let mut next = Tissue::new();
            for &g in front.keys() {
                for d in NEIGHBORS {
                    let n = g + d;
                    if let Some(&cell) = p.cells.get(&n)
                        && mat::is_bloom(cell.1)
                        && seen.insert(n)
                    {
                        next.insert(n, cell);
                    }
                }
            }
            layers.push(front);
            front = next;
        }
        Self { collar, bud, next: layers.len(), layers, air: p.surface.air.clone(), credit: 0. }
    }

    fn active(&self) -> bool {
        self.next < self.layers.len()
    }
}

impl Specimen {
    pub(super) fn remember_flower(&mut self) {
        if flowering(self.species)
            && self.flower.is_none()
            && matches!(self.life, Life::Rooted)
            && self.cells.values().any(|v| mat::is_bloom(v.1))
        {
            self.flower = Flower::trace(self).map(Box::new);
        }
    }

    pub(super) fn check_stalk(&mut self) {
        let Some(flower) = &mut self.flower else { return };
        if self.cells.values().any(|&(q, m)| q > SLIVER && mat::is_bloom(m)) {
            return;
        }
        // A replacement bud must finish its own bloom before setting seed.
        if matches!(self.cycle, super::seeds::Cycle::Open(_) | super::seeds::Cycle::Ripening(_)) {
            self.cycle = super::seeds::Cycle::Ready;
        }
        if self.species == CORAL_STAR {
            self.cut = true;
            self.shoots.clear();
        }
        if flower.bud == 0 {
            flower.next = 0;
            flower.credit = 0.;
            return;
        }
        if !self.cells.contains_key(&flower.collar) {
            flower.next = flower.layers.len();
            return;
        }
        // A sliver left by the blade cannot carry the next section.
        let next = flower.layers[..flower.bud]
            .iter()
            .rposition(|layer| layer.keys().any(|g| self.cells.get(g).is_some_and(|v| v.0 > SLIVER)))
            .map_or(flower.layers.len(), |i| i + 1);
        if next != flower.next {
            flower.next = next;
            flower.credit = 0.;
        }
    }

    // Keep a small seed head at each attachment. The rest of the petals
    // brown in place and slide into the litter bed the following morning.
    pub(super) fn set_seed(&mut self) -> bool {
        let Some(f) = self.flower.as_ref() else { return false };
        let mut viable = false;
        for (i, layer) in f.layers[f.bud..].iter().enumerate() {
            for g in layer.keys() {
                if let Some((_, m)) = self.cells.get_mut(g)
                    && mat::is_bloom(*m)
                {
                    *m = if i < 2 {
                        viable = true;
                        90
                    } else {
                        mat::LITTER
                    };
                }
            }
        }
        self.surface.dirty = true;
        viable
    }

    pub(super) fn flower_stage(&self) -> Option<&'static str> {
        let flower = self.flower.as_ref().filter(|f| f.active())?;
        Some(if flower.next <= flower.bud {
            "New stalk"
        } else if flower.next <= flower.bud + 3 {
            "Bud"
        } else {
            "Opening"
        })
    }

    pub(super) fn regrow_flower(&mut self, terrain: &Terrain, eye: Vec3) -> bool {
        let Some(flower) = self.flower.as_mut().filter(|f| f.active()) else { return false };
        if self.hydration < 0.4
            || self.water < 0.2
            || self.reserve < 0.3
            || !self.cells.get(&flower.collar).is_some_and(|&(q, m)| q > SLIVER && m != mat::LITTER)
            || !terrain.sample(flower.collar - IVec3::Y).is_some_and(|(q, m)| q > 0 && mat::is_ground(m))
        {
            return false;
        }

        // At most three layers per night in full sun. Save fractional
        // progress in poor conditions, and spend only for tissue added.
        let rate = 3. * self.water * (0.25 + 0.75 * self.light) * (1. - self.buried);
        flower.credit = (flower.credit + rate).min(3.9);
        let mut grew = false;
        while flower.active() && flower.credit >= 1. {
            let layer = &flower.layers[flower.next];
            let cost = 0.09 + 0.0015 * layer.len() as f32;
            if self.reserve < cost + 0.18
                || layer.keys().any(|&g| {
                    let delta = world(g) - eye;
                    (delta.xz().length() < 0.65 && delta.y.abs() < 2.)
                        || !terrain.sample(g).is_some_and(|(q, _)| q <= 0)
                })
            {
                break;
            }
            let mut added = false;
            for (&g, &cell) in layer {
                if self.cells.get(&g).is_some_and(|v| v.0 > SLIVER)
                    || !NEIGHBORS
                        .iter()
                        .any(|d| self.cells.get(&(g + d)).is_some_and(|&(q, m)| q > SLIVER && m != mat::LITTER))
                {
                    continue;
                }
                self.cells.insert(g, cell);
                let air = Arc::make_mut(&mut self.surface.air);
                air.remove(&g);
                for d in NEIGHBORS {
                    let n = g + d;
                    if !self.cells.contains_key(&n)
                        && let Some(&v) = flower.air.get(&n)
                    {
                        air.insert(n, v);
                    }
                }
                added = true;
            }
            if !added {
                break;
            }
            self.reserve -= cost;
            flower.credit -= 1.;
            flower.next += 1;
            self.surface.dirty = true;
            grew = true;
        }
        grew
    }
}
