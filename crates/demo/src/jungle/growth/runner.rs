//! The jade runner has several soil anchors on one continuous field.
//! Until a node takes root, the stolon is its only source of support.
use super::{Life, Specimen, Surface, Tissue, bed::Bed, components, soil, world};
use bevy::prelude::*;
use facet::{Terrain, mat};

pub(super) const JADE: usize = 15;
const STRIDE: i32 = 8;

pub(super) struct Runner {
    pub roots: Vec<IVec3>,
    tip: IVec3,
    direction: IVec3,
    pause: u8,
    wound: Option<IVec2>,
}

impl Runner {
    pub fn new(root: IVec3) -> Self {
        let direction =
            [IVec3::X, IVec3::Z, IVec3::NEG_X, IVec3::NEG_Z][(root.x + root.z).rem_euclid(4) as usize];
        Self { roots: vec![root], tip: root + IVec3::Y, direction, pause: 4, wound: None }
    }

    pub fn near(&self, hit: Vec3) -> bool {
        self.roots.iter().any(|&r| world(r).distance(hit) < 2.)
    }

    fn supported(&self, terrain: &Terrain, cells: &Tissue) -> Vec<IVec3> {
        self.roots
            .iter()
            .copied()
            .filter(|&g| {
                cells.get(&(g + IVec3::Y)).is_some_and(|&(q, m)| q > super::SLIVER && mat::is_foliage(m))
                    && terrain.sample(g).is_some_and(|(q, m)| q > 0 && mat::is_ground(m))
            })
            .collect()
    }

    fn grow(&mut self, p: &mut Specimen, terrain: &mut Terrain, bed: &Bed, eye: Vec3) -> bool {
        if self.pause > 0 {
            self.pause -= 1;
            return false;
        }
        if self.roots.len() >= 5
            || p.reserve < 0.32
            || p.hydration < 0.46
            || p.water < 0.27
            || p.buried > 0.6
            || !p.cells.contains_key(&self.tip)
        {
            return false;
        }
        let last = *self.roots.last().unwrap();
        let ready = |tip: IVec3| tip.xz().distance_squared(last.xz()) >= STRIDE * STRIDE;
        if ready(self.tip) {
            let node = self.tip - IVec3::Y;
            if bed.covered(node.xz())
                || world(node).xz().distance(eye.xz()) < 1.35
                || !terrain
                    .sample(node)
                    .is_some_and(|(q, m)| q > 0 && mat::is_ground(m) && bed.water.supply(node.xz(), m) > 0.38)
            {
                return false;
            }
            self.roots.push(node);
            self.wound = None;
            self.pause = 1;
            p.cells.insert(node, (38, 26));
            // A low rosette at each node. Keep the blade bases narrow
            // so cutting the internode actually divides the two plants.
            for side in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
                let start = self.tip + side;
                let end = start + side;
                let mut last = self.tip;
                for (g, cell) in [(start, (32, 32)), (end, (27, 32)), (end + IVec3::Y, (17, 33))] {
                    if !terrain.sample(g).is_some_and(|v| v.0 <= 0) {
                        break;
                    }
                    p.cells.entry(g).or_insert(cell);
                    last = g;
                }
                if last == end + IVec3::Y
                    && side.z != 0
                    && terrain.sample(start + IVec3::Y).is_some_and(|v| v.0 <= 0)
                {
                    p.cells.insert(start + IVec3::Y, (25, 32));
                }
            }
            for (dy, cell) in [(1, (31, 28)), (2, (14, 29))] {
                let g = self.tip + IVec3::Y * dy;
                if !terrain.sample(g).is_some_and(|v| v.0 <= 0) {
                    break;
                }
                p.cells.insert(g, cell);
            }
            p.surface.dirty = true;
            p.reserve -= 0.26;
            return true;
        }
        let mut grew = false;
        for _ in 0..2 {
            let turn = IVec3::new(-self.direction.z, 0, self.direction.x);
            let mut best = None;
            for dir in [self.direction, turn, -turn] {
                let Some((ground, h)) = soil(terrain, self.tip + dir) else { continue };
                if h < 0. {
                    continue;
                }
                let tip = ground + IVec3::Y;
                // A replacement shoot starts on the intact side of a
                // severed node. Keep it off the fresh cut until it roots.
                if self.wound.is_some_and(|hit| (tip - last).xz().dot(hit - last.xz()) > 0) {
                    continue;
                }
                if (tip.y - self.tip.y).abs() > 1
                    || bed.covered(tip.xz())
                    || tip.xz().distance_squared(last.xz()) < self.tip.xz().distance_squared(last.xz())
                    || terrain.sample(tip).is_none_or(|v| v.0 > 0)
                    || world(tip).xz().distance(eye.xz()) < 0.8
                {
                    continue;
                }
                let m = terrain.sample(ground).unwrap().1;
                let supply = bed.water.supply(tip.xz(), m);
                if supply < 0.24 || matches!(m, mat::LITTER | mat::STONE) {
                    continue;
                }
                let score = supply + if dir == self.direction { 0.38 } else { 0. };
                if best.is_none_or(|(s, _, _)| score > s) {
                    best = Some((score, dir, tip));
                }
            }
            let Some((_, dir, tip)) = best else { break };
            // A one-sample rise needs a face neighbor on the higher side.
            let bridge = if tip.y > self.tip.y { self.tip + IVec3::Y } else { self.tip + dir };
            for g in [bridge, tip] {
                p.cells.entry(g).or_insert((33, 26));
                std::sync::Arc::make_mut(&mut p.surface.air).remove(&g);
            }
            self.tip = tip;
            self.direction = dir;
            p.reserve -= 0.055;
            p.surface.dirty = true;
            grew = true;
            if ready(tip) {
                break;
            }
        }
        grew
    }
}

impl Specimen {
    pub(super) fn extend_runner(&mut self, terrain: &mut Terrain, bed: &Bed, eye: Vec3) -> bool {
        let Some(mut runner) = self.runner.take() else {
            return false;
        };
        let grew = runner.grow(self, terrain, bed, eye);
        self.runner = Some(runner);
        grew
    }

    // Each independently supported section keeps its own tissue. Split
    // reserves and today's earnings, never credit both ends the full amount.
    pub(super) fn split_runner(
        &mut self,
        terrain: &Terrain,
        hit: Vec3,
        loose: &mut Vec<Tissue>,
        children: &mut Vec<Self>,
    ) {
        let runner = self.runner.take().unwrap();
        let mut rooted = vec![];
        for cells in components(std::mem::take(&mut self.cells)) {
            let roots = runner.supported(terrain, &cells);
            if roots.is_empty() {
                loose.push(cells);
            } else {
                rooted.push((cells, roots));
            }
        }
        let total: usize = rooted.iter().map(|(c, _)| c.len()).sum();
        let (reserve, income) = (self.reserve, self.income);
        self.surface.dirty = true;
        rooted.sort_by_key(|(_, r)| !r.contains(&self.root));
        for (i, (cells, roots)) in rooted.into_iter().enumerate() {
            let root = roots[0];
            let end = *roots.last().unwrap();
            let growth = if cells.contains_key(&runner.tip) {
                Runner { roots, ..runner }
            } else {
                let wound = super::grid(hit).xz();
                let away = end.xz() - wound;
                let direction = if away.x.abs() > away.y.abs() {
                    IVec3::X * away.x.signum()
                } else if away.y != 0 {
                    IVec3::Z * away.y.signum()
                } else {
                    -runner.direction
                };
                Runner { roots, tip: end + IVec3::Y, direction, pause: 2, wound: Some(wound) }
            };
            let share = cells.len() as f32 / total as f32;
            let p = if i == 0 {
                &mut *self
            } else {
                let mut surface = Surface { air: self.surface.air.clone(), dirty: true, ..default() };
                surface.trim(&cells);
                children.push(Self {
                    species: JADE,
                    seed: false,
                    life: Life::Rooted,
                    hydration: self.hydration,
                    surface,
                    ..Self::pioneer(root)
                });
                children.last_mut().unwrap()
            };
            p.root = root;
            p.cells = cells;
            p.runner = Some(growth);
            p.reserve = reserve * share;
            p.income = income * share;
        }
    }
}
