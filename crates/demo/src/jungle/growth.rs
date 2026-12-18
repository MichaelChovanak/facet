//! Daylight fills reserves. At night buds add tissue to the existing field.
//! Each specimen owns its live solid samples, even where two crowns overlap.
//! Support through another tree cannot feed a severed branch. Only a reset
//! regenerates the original glade, so digging and wounds survive the night.

mod balance;
mod bed;
mod fall;
mod field;
mod flower;
mod life;
mod litter;
mod seedling;
mod runner;
mod seeds;
mod wood;
pub(super) use litter::slump;
pub(super) use seeds::disperse;
pub(super) use bed::MULCH;
use field::{Piece, Surface};
use life::Life;
pub(super) use field::sync;
pub(super) use fall::animate;
use super::{Plant, VOXEL};
use bevy::prelude::*;
use facet::{Brush, Shape, Terrain, field::quantize, mat, query::SLIVER};
use std::collections::{HashMap, HashSet};

const NEIGHBORS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];
// A cut can release several separate leaves. Keep each connected piece
// in the original grid and use a stable order for the physics solver.
fn components(mut cells: Tissue) -> impl Iterator<Item = Tissue> {
    let mut seeds: Vec<_> = cells.keys().copied().collect();
    seeds.sort_unstable_by_key(|g| (g.y, g.z, g.x));
    seeds.into_iter().filter_map(move |start| {
        if !cells.contains_key(&start) { return None; }
        let mut piece = Tissue::new();
        let mut stack = vec![start];
        while let Some(g) = stack.pop() {
            let Some(cell) = cells.remove(&g) else { continue };
            piece.insert(g, cell);
            for d in NEIGHBORS { stack.push(g+d); }
        }
        Some(piece)
    })
}

// The tool destroys wood in its kerf. Soft material still has volume,
// even if the entire leaf fit in the bite. Keep that material separate
// from the unsupported crowns so it cannot bridge the cut again.
fn take_scraps(cells: &mut Tissue, lost: HashSet<IVec3>, species: usize) -> Tissue {
    lost.into_iter().filter_map(|g| {
        let cell = cells.remove(&g)?;
        (!balance::woody(species, cell.1)).then_some((g, cell))
    }).collect()
}

type Sky = HashMap<IVec2, i32>;
type Tissue = HashMap<IVec3, (i8, u8)>;

fn world(g: IVec3) -> Vec3 { g.as_vec3() * VOXEL }
fn grid(p: Vec3) -> IVec3 { (p / VOXEL).round().as_ivec3() }
fn radial(angle: f32) -> Vec3 { Vec3::new(angle.cos(), 0., angle.sin()) }

// Find the actual ground crossing, including mounds and excavations.
// A dead log above the ground is not itself a rooting surface.
fn soil(terrain: &Terrain, g: IVec3) -> Option<(IVec3, f32)> {
    let mut above = -64;
    let ceiling = if let Some((h,_)) = terrain.generated_ground(world(g).x, world(g).z) {
        (h / VOXEL).ceil() as i32 + bed::CEILING
    } else if super::outcrop::contains(g) { 30 } else { bed::CEILING };
    for y in (-32..=ceiling).rev() {
        let p = g.with_y(y);
        let (q, m) = terrain.sample(p)?;
        if q > 0 && mat::is_ground(m) {
            let edge = q as f32 / (q as f32 - above as f32);
            return Some((p, (y as f32 + edge) * VOXEL));
        }
        above = if q > 0 { -64 } else { q };
    }
    None
}

struct Shoot {
    tip: Vec3,
    heading: f32,
    length: f32,
    limit: f32,
    branch: bool,
}

struct Specimen {
    species: usize,
    root: IVec3,
    cells: Tissue,
    surface: Surface,
    pieces: Vec<Piece>,
    life: Life,
    hydration: f32,
    shoots: Vec<Shoot>,
    flower: Option<Box<flower::Flower>>,
    juvenile: Option<seedling::Seedling>,
    cycle: seeds::Cycle,
    runner: Option<runner::Runner>,
    reserve: f32,
    income: f32,
    light: f32,
    water: f32,
    cut: bool,
    seed: bool,
    sections: HashMap<i32, usize>,
    support: f32,
    leaf_area: f32,
    buried: f32,
}

impl Specimen {
    fn new(plant: &Plant) -> Self {
        let mut cells = Tissue::new();
        for (i, pair) in plant.samples.chunks_exact(2).enumerate() {
            let q = pair[0] as i8;
            if q <= 0 { continue; }
            let i = i as i32;
            let row = i / plant.size.x;
            let g = plant.min + IVec3::new(i % plant.size.x, row / plant.size.z, row % plant.size.z);
            cells.insert(g, (q, pair[1]));
        }
        Self {
            runner: (plant.species == runner::JADE).then(|| runner::Runner::new(plant.root)),
            surface: Surface::authored(plant, &cells), pieces: vec![], life: Life::Rooted, hydration: 1.,
            species: plant.species, root: plant.root, cells, shoots: Vec::new(), flower: None, juvenile: None, cycle: seeds::Cycle::Ready,
            reserve: 1.8, income: 0., light: 0., water: 0., cut: false, seed: false,
            sections: HashMap::new(), support: 1., leaf_area: 0., buried: 0.,
        }
    }

    fn pioneer(root: IVec3) -> Self {
        Self {
            runner: None, surface: Surface::default(), pieces: vec![], life: Life::Rooted, hydration: 1.,
            species: flower::CORAL_STAR, root, cells: Tissue::new(), shoots: Vec::new(), flower: None, juvenile: None, cycle: seeds::Cycle::Ready,
            reserve: 0.35, income: 0., light: 0., water: 0., cut: false, seed: true,
            sections: HashMap::new(), support: 1., leaf_area: 0., buried: 0.,
        }
    }

    fn is_tree(&self) -> bool { (25..=32).contains(&self.species) }

    fn name(&self) -> &'static str {
        match self.species {
            25 => "Fruit palm", 26 => "Shelf fruit", 27 => "Paddle crown", 28 => "Coral canopy",
            29 => "Jade crown", 30 => "Blue spire", 31 => "Arch tree", 32 => "Vine palm",
            _ => "Coral star",
        }
    }

    // Traverse only this individual's remaining wood and foliage. The field
    // sampler placed the root collar at y=0. Shoots growing in play start
    // one sample above the soil anchor. Check for actual soil underneath.
    fn prune(&mut self, terrain: &Terrain, removed: &mut Tissue) {
        let mut seen = HashSet::new();
        let mut stack = Vec::new();
        for (&g, &(q, _)) in &self.cells {
            if g.y <= self.root.y + i32::from(self.seed || !self.pieces.is_empty()) && q > SLIVER && (1..=4).any(|d| {
                terrain.sample(g - IVec3::Y * d).is_some_and(|(v, m)| v > 0 && mat::is_ground(m))
            }) {
                stack.push(g);
                seen.insert(g);
            }
        }
        while let Some(g) = stack.pop() {
            for d in NEIGHBORS {
                let neighbor = g + d;
                if self.cells.get(&neighbor).is_some_and(|&(q, _)| q > SLIVER) && seen.insert(neighbor) {
                    stack.push(neighbor);
                }
            }
        }
        self.cells.retain(|&g, cell| {
            let keep = seen.contains(&g) || (cell.0 <= SLIVER && NEIGHBORS.iter().any(|d| seen.contains(&(g + d))));
            if !keep { removed.insert(g, *cell); }
            keep
        });
        self.shoots.retain(|shoot| seen.contains(&grid(shoot.tip)));
    }

    fn highest(&self) -> i32 { self.cells.keys().map(|g| g.y).max().unwrap_or(0) }

    fn release_buds(&mut self) {
        self.cut = true;
        self.shoots.clear();
        self.sections.clear();
        self.support = 1.;
        // Keep the injury visible. Grow from the two sides immediately
        // below it. A stump with no living collar cannot resprout.
        let height = self.highest();
        if height < self.root.y + 2 || self.reserve < 0.24 { return; }
        let angle = (self.root.x as f32 * 1.17 + self.root.z as f32 * 0.38).sin() * 0.78;
        for (i, side) in [angle, angle + std::f32::consts::PI].into_iter().enumerate() {
            let y = (height - 1 - i as i32).max(self.root.y + 1);
            let target = world(self.root.with_y(y)) + radial(side) * 0.65;
            let Some(&g) = self.cells.keys().filter(|g| g.y == y).min_by_key(|&&g| {
                (world(g).distance_squared(target).to_bits(), g.x, g.z)
            }) else { continue };
            self.shoots.push(Shoot {
                tip: world(g), heading: side, length: 0., limit: if i == 0 { 6.5 } else { 5. }, branch: false,
            });
        }
    }

    // Probe the sky vertically and through four nearby gaps. A canopy
    // casts more shade than a single leaf. Light also guides each new tip.
    fn exposure(terrain: &Terrain, sky: &Sky, origin: Vec3) -> f32 {
        let mut blocked = 0;
        let g = grid(origin);
        for offset in [IVec3::ZERO, IVec3::X * 3, IVec3::NEG_X * 3, IVec3::Z * 3, IVec3::NEG_Z * 3] {
            if sky.get(&(g + offset).xz()).is_some_and(|&top| top >= g.y + 4)
                || (g.y + 4..=g.y + 58).any(|y| terrain.sample(g.with_y(y) + offset).is_some_and(|(q, _)| q > 0)) {
                blocked += 1;
            }
        }
        1. - blocked as f32 * 0.14
    }

    fn probes(&self) -> [IVec3; 5] {
        if let Some(runner) = &self.runner && runner.roots.len() > 1 {
            return std::array::from_fn(|i| runner.roots[i % runner.roots.len()]);
        }
        [IVec3::ZERO, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z].map(|d| self.root + d * 3)
    }

    fn sense(&mut self, terrain: &Terrain, bed: &bed::Bed, sky: &Sky, lit: usize, leaves: usize, exposed: usize) {
        self.leaf_area = leaves as f32 * VOXEL * VOXEL;
        self.buried = if leaves > 0 { 1. - exposed as f32 / leaves as f32 } else { 0. };
        self.light = if leaves > 0 { lit as f32 / leaves as f32 }
            else if self.cells.is_empty() && bed.covered(self.root.xz()) { 0. }
            else { Self::exposure(terrain, sky, world(self.root.with_y(self.highest().max(self.root.y)))) };
        // A new root draws water through the specific patch it reached.
        // Digging out the patch can starve a formerly successful cutting.
        if !matches!(self.life, Life::Rooted) || (!self.pieces.is_empty() &&
            !terrain.sample(self.root).is_some_and(|(q, m)| q > 0 && mat::is_ground(m))) {
            self.water = 0.;
            return;
        }
        self.water = self.probes().iter().map(|&p| {
            let Some((site, height)) = soil(terrain, p) else { return 0. };
            if (height - world(p).y).abs() > 0.85 { return 0.; }
            bed.water.supply(p.xz(), terrain.sample(site).unwrap().1)
        }).sum::<f32>() / 5.;
    }

    fn collect(&mut self, daylight: f32) {
        // A small amount of diffuse light reaches shaded leaves. Bare
        // stumps can only spend what the tree stored before the cut.
        let supply = match self.life {
            Life::Rooted => self.water,
            Life::Severed { .. } => self.hydration * 0.085,
            Life::Clipped | Life::Dead(_) => return,
        };
        let foliage = (self.leaf_area / if self.is_tree() { 2. } else { 0.5 }).min(1.);
        // A leaf in canopy shade still gets diffuse light. Below a solid
        // surface it gets neither. Spend reserves in proportion to the
        // time smothered, so uncovering a plant partway through a day helps.
        let diffuse = 0.15 * (1. - self.buried);
        self.income += daylight * (diffuse + self.light * 0.85) * supply * foliage * 1.55;
        if matches!(self.life, Life::Rooted) {
            self.reserve = (self.reserve - daylight * 0.63 * self.buried.powi(2)).max(0.);
        }
    }

    // Only append new tissue. A later growth step never stamps a whole
    // mature recipe over a wound. Store a core thick enough to survive the
    // engine's face-connected loose-piece test on this quarter-metre grid.
    fn stroke(&mut self, terrain: &mut Terrain, a: Vec3, b: Vec3, radius: f32, vertical: f32, m: u8) {
        let pad = Vec3::splat(radius + VOXEL);
        let lo = grid(a.min(b) - pad);
        let hi = grid(a.max(b) + pad);
        let axis = b - a;
        for y in lo.y.max(0)..=hi.y {
            for z in lo.z..=hi.z {
                for x in lo.x..=hi.x {
                    let g = IVec3::new(x, y, z);
                    let offset = world(g) - a;
                    let t = (offset.dot(axis) / axis.length_squared().max(1e-6)).clamp(0., 1.);
                    let mut delta = offset - t * axis;
                    delta.y /= vertical;
                    let q = quantize((radius - delta.length()) / VOXEL);
                    if !terrain.sample(g).is_some_and(|(q, _)| q <= 0) { continue; }
                    if q > SLIVER && self.cells.get(&g).is_none_or(|&(v, _)| q > v) {
                        self.cells.insert(g, (q, m));
                    }
                    if q <= 0 && q > -127 && !self.cells.contains_key(&g) {
                        let v = std::sync::Arc::make_mut(&mut self.surface.air).entry(g).or_insert((q, 0));
                        v.0 = v.0.max(q);
                    }
                    self.surface.dirty = true;
                }
            }
        }
    }

    fn leaves(&mut self, terrain: &mut Terrain, p: Vec3, angle: f32, size: f32) {
        for i in 0..3 {
            let side = radial(angle + i as f32 * 2.094);
            let tip = p + side * size + Vec3::Y * (0.14 + 0.12 * i as f32);
            self.stroke(terrain, p, tip, 0.26 + 0.12 * size, 0.63, [26, 28, 25][i]);
        }
    }

    fn grow(&mut self, terrain: &mut Terrain, sky: &Sky, eye: Vec3) -> bool {
        self.reserve = (self.reserve + self.income - 0.05).clamp(0., 2.6);
        self.income = 0.;
        if self.buried >= 1. || self.water == 0. || self.reserve < 0.08 { return false; }
        if let Some(mut seedling) = self.juvenile.take() {
            let grew = seedling.advance(self, terrain, eye);
            if !seedling.mature() { self.juvenile = Some(seedling); }
            return grew;
        }
        if self.flower.is_some() && self.shoots.is_empty() && !matches!(self.cycle, seeds::Cycle::Rest(_)) {
            return self.regrow_flower(terrain, eye);
        }
        if self.seed && self.shoots.is_empty() && !self.cut {
            let base = world(self.root);
            if self.light < 0.38 || terrain.density(base - Vec3::Y * VOXEL) <= 0. { return false; }
            self.shoots.push(Shoot { tip: base, heading: 0., length: 0., limit: 1.55, branch: false });
        }
        let mut work = std::mem::take(&mut self.shoots);
        let active = work.iter().filter(|s| s.length < s.limit).count();
        if active == 0 { self.shoots = work; return false; }
        let budget = (self.reserve / active as f32).min(0.45);
        let mut grew = false;
        for shoot in &mut work {
            if shoot.length >= shoot.limit { continue; }
            let old = shoot.length;
            let speed = if self.seed { 1.2 } else if shoot.branch { 1.6 } else { 2.7 };
            let length = (budget * speed * (self.water * (0.65 + self.light * 0.5)).min(1.)).min(shoot.limit - old);
            let mut best = None;
            for turn in [0., 0.64, -0.64, 1.25, -1.25] {
                let angle = shoot.heading + turn;
                let side = if self.seed { 0.13 } else if shoot.branch { 1.9 } else if old < 1.8 { 1.2 } else { 0.23 };
                let dir = (Vec3::Y + radial(angle) * side).normalize();
                let tip = shoot.tip + dir * length;
                let clearance = if self.seed { 0.95 } else { 1.7 };
                if tip.xz().distance(eye.xz()) < clearance && (eye.y - tip.y).abs() < 2.8 { continue; }
                let probe = tip + dir * 0.35;
                if terrain.density(probe) > 0. && !self.cells.contains_key(&grid(probe)) { continue; }
                let score = Self::exposure(terrain, sky, tip) - turn.abs() * 0.11;
                if best.is_none_or(|(v, _, _)| score > v) { best = Some((score, tip, angle)); }
            }
            let Some((_, tip, angle)) = best else { continue };
            self.reserve -= length / speed;
            let radius = if self.seed || shoot.branch { 0.245 } else { 0.32 };
            self.stroke(terrain, shoot.tip, tip, radius, 1., if self.seed { 25 } else { 105 });
            shoot.tip = tip;
            shoot.length = (old + length).min(shoot.limit);
            grew = true;
            if self.seed {
                if old == 0. { self.leaves(terrain, tip, angle, 0.49); }
                if shoot.length >= shoot.limit {
                    for i in 0..6 {
                        let end = tip + radial(i as f32 * 1.047) * 0.61 + Vec3::Y * 0.16;
                        self.stroke(terrain, tip, end, 0.28, 0.7, 95);
                    }
                    self.stroke(terrain, tip, tip + Vec3::Y * 0.34, 0.25, 1., 91);
                }
            } else {
                if old == 0. || (old / 1.5).floor() < (shoot.length / 1.5).floor() {
                    self.leaves(terrain, tip, angle, 0.57);
                }
                if !shoot.branch && old < 2.4 && shoot.length >= 2.4 {
                    for offset in [-1.3, 1.3] {
                        self.shoots.push(Shoot { tip, heading: angle + offset, length: 0., limit: 2.1, branch: true });
                    }
                }
                if shoot.length >= shoot.limit {
                    for i in 0..5 {
                        let end = tip + radial(angle + i as f32 * 1.257) * 1.13;
                        self.stroke(terrain, tip, end, 0.87, 0.58, 25);
                        self.stroke(terrain, tip + Vec3::Y * 0.43, end + Vec3::Y * 0.35, 0.72, 0.61, 27);
                    }
                }
            }
        }
        work.append(&mut self.shoots);
        self.shoots = work;
        grew
    }
}

#[derive(Resource)]
pub(super) struct Stand {
    plants: Vec<Specimen>,
    changed: bool,
    pending: Vec<fall::Falling>,
    gaps: Vec<(IVec3, u8)>,
    nursery: seeds::Nursery,
    litter: litter::Litter,
    bed: bed::Bed,
    retired: Vec<Entity>,
    fresh: bool,
    sky: Sky,
    seed: u32,
}

impl Stand {
    pub(super) fn new(bed: &[Plant]) -> Self {
        Self::plant(bed, None)
    }

    pub(super) fn plant(bed: &[Plant], seeds: Option<&[IVec3]>) -> Self {
        let plants = bed.iter().map(Specimen::new).collect();
        let mut stand = Self {
            nursery: seeds::Nursery::new(bed, seeds.is_some()),
            plants, changed: true, pending: Vec::new(), gaps: vec![], retired: vec![], fresh: true,
            litter: litter::Litter::default(), bed: bed::Bed::default(), sky: Sky::new(), seed: crate::args::arg("--seed").unwrap_or(7),
        };
        if let Some(seeds) = seeds {
            stand.plants.extend(seeds.iter().copied().map(Specimen::pioneer));
            stand.bed.water.island();
            return stand;
        }
        // A few patches already germinating along the trail.
        for p in [Vec3::new(-3.4, 0., 17.), Vec3::new(1.5, 0., 14.), Vec3::new(0.9, 0., 7.5)] {
            stand.plants.push(Specimen::pioneer(grid(p)));
        }
        if bed.iter().any(|p| super::outcrop::contains(p.root)) {
            for (x,z) in [(-19.75,-1.5), (-19.5,-6.75), (-22.,-2.25), (-21.5,0.)] {
                let (x,z) = super::outcrop::position(x,z);
                let g = super::outcrop::root(grid(Vec3::new(x,0.,z)));
                stand.plants.push(Specimen::pioneer(g));
            }
        }
        stand
    }

    // Aim at the live link between the first two nodes. Changes in
    // soil moisture can turn a runner away from its initial direction.
    pub(super) fn cut_runner_link(&mut self, terrain: &mut Terrain, root: Vec3) -> Option<String> {
        let p = self.plants.iter().find(|p| p.root == grid(root) && p.runner.is_some())?;
        let roots = &p.runner.as_ref()?.roots;
        let mid = world(roots[0]).lerp(world(*roots.get(1)?), 0.5) + Vec3::Y * VOXEL;
        let point = p.cells.keys().map(|&g| world(g))
            .min_by_key(|pos| (pos.distance_squared(mid).to_bits(), grid(*pos).to_array()))?;
        let (id, hit) = Self::pick(terrain, point + Vec3::Y, Vec3::NEG_Y, 1.4)?;
        if id.is_none() || id != p.surface.entity { return None; }
        self.carve(terrain, id, hit)
    }

    pub(super) fn target(&self, camera: &Transform) -> Option<usize> {
        let forward = camera.forward().xz().normalize_or_zero();
        self.plants.iter().enumerate().filter(|(_, p)| p.is_tree() && !p.cells.is_empty() && matches!(p.life, Life::Rooted)).filter_map(|(i, p)| {
            let to = world(p.root) - camera.translation;
            let facing = to.xz().normalize_or_zero().dot(forward);
            let distance = to.xz().length();
            (distance < 5.5 && facing > 0.65 && to.y.abs() < 5.).then_some((i, distance - facing * 4.))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    pub(super) fn water_info(&self, terrain: &Terrain, camera: &Transform) -> String {
        let water = &self.bed.water;
        let pos = terrain.raycast(camera.translation, *camera.forward(), 32.)
            .map_or(camera.translation, |hit| hit.point);
        let g = grid(pos);
        let Some((base, _)) = soil(terrain, g) else { return String::new() };
        let material = terrain.sample(g).filter(|(q,m)| *q > 0 && *m == mat::WOOD)
            .or_else(|| terrain.sample(base)).unwrap().1;
        let mut line = format!("{}    /    {}", water.weather(), water.describe(base, material));
        let nearest = self.plants.iter()
            .filter(|p| !p.is_tree() && matches!(p.life, Life::Rooted) && !p.cells.is_empty())
            .map(|p| {
                let distance = p.runner.as_ref().map_or_else(|| p.root.xz().distance_squared(g.xz()),
                    |r| r.roots.iter().map(|root| root.xz().distance_squared(g.xz())).min().unwrap());
                (distance,p)
            })
            .filter(|(d,_)| *d <= 16).min_by_key(|(d,_)| *d);
        if let Some((_, p)) = nearest {
            let label = if p.runner.is_some() { "Jade runner" } else if p.juvenile.is_some() { "Seedling" } else {
                p.flower_stage().or_else(|| p.cycle.label()).unwrap_or("Groundcover")
            };
            line.push_str(&format!("\n{label}    /    Light {:.0}%    Buried {:.0}%    Reserve {:.0}%",
                p.light * 100., p.buried * 100., (p.reserve + p.income).min(2.6) / 2.6 * 100.));
            if let Some(r) = &p.runner { line.push_str(&format!("    Root nodes {}",r.roots.len())); }
        }
        let seeds = self.nursery.nearby(g.xz());
        if seeds > 0 { line.push_str(&format!("    Dormant seeds {seeds}")); }
        line
    }

    pub(super) fn describe(&self, i: usize) -> String {
        let p = &self.plants[i];
        let action = if !p.cut { "Q  Fell" } else if p.shoots.is_empty() { "Stump" }
            else if p.shoots[0].length < 0.1 { "Living buds" } else { "Q  Coppice" };
        let support = if p.support < 1. { format!("    Support {:.0}%", p.support * 100.) } else { String::new() };
        format!("{action}   /   {}     Light {:.0}%    Water {:.0}%    Reserve {:.0}%{support}", p.name(), p.light * 100., p.water * 100., 100. * (p.reserve + p.income).min(2.6) / 2.6)
    }

    pub(super) fn fell(&mut self, terrain: &mut Terrain, i: usize, eye: Vec3) -> String {
        let tree = &self.plants[i];
        if tree.cut && tree.highest() <= tree.root.y+4 { return "Only the stump remains".into(); }
        self.break_at(terrain, i, balance::chop(tree, eye))
    }

    fn break_at(&mut self, terrain: &mut Terrain, i: usize, hinge: balance::Break) -> String {
        let tree = &mut self.plants[i];
        let mut removed = Tissue::new();
        tree.cells.retain(|&g, cell| {
            if g.y >= hinge.layer { removed.insert(g, *cell); }
            g.y < hinge.layer
        });
        tree.prune(terrain, &mut removed);
        tree.surface.dirty = true;
        if !removed.is_empty() {
            self.pending.push(fall::Falling::new(i, hinge, removed, tree));
        }
        tree.release_buds();
        let message = format!("{} felled    /    {} living buds", tree.name(), tree.shoots.len());
        self.changed = true;
        message
    }

    pub(super) fn carve(&mut self, terrain: &mut Terrain, owner: Option<Entity>, at: Vec3) -> Option<String> {
        if owner.is_none() {
            if !terrain.sculpt(Shape::Sphere { center: at, radius: 0.52 }, Brush::Remove) { return None; }
            terrain.carved.clear();
            terrain.debris.clear();
        }
        let mut breaks = Vec::new();
        let mut children = Vec::new();
        for (i, p) in self.plants.iter_mut().enumerate() {
            if let Some(id) = owner {
                if let Some(part) = p.pieces.iter_mut().find(|part| part.surface.entity == Some(id)) {
                    let lost = part.surface.bite(&mut part.cells, at, terrain.bite, p.species);
                    if !lost.is_empty() {
                        let scraps = take_scraps(&mut part.cells, lost, p.species);
                        let mut loose = Vec::new();
                        // A fallen branch no longer has an upright root to
                        // trace. Keep fragments with wood or soil contact.
                        for piece in components(std::mem::take(&mut part.cells)) {
                            let supported = piece.values().any(|v| balance::woody(p.species, v.1))
                                || piece.keys().any(|&g| {
                                    let point = part.surface.point(g);
                                    soil(terrain, grid(point)).is_some_and(|(_, h)| point.y <= h + VOXEL)
                                });
                            if supported { part.cells.extend(piece); } else { loose.push(piece); }
                        }
                        loose.extend(components(scraps));
                        if !loose.is_empty() {
                            self.pending.push(fall::Falling::clippings(i, at, loose, p.species, &part.surface));
                        }
                        part.surface.bent.retain(|g, _| part.cells.contains_key(g));
                        part.surface.trim(&part.cells);
                    }
                    self.changed = true;
                    return Some(p.status());
                }
                if p.surface.entity != Some(id) { continue; }
            } else if world(p.root).distance(at) > 2. && !p.runner.as_ref().is_some_and(|r| r.near(at)) { continue; }

            if p.juvenile.is_none() { p.remember_flower(); }
            let was_tall = p.is_tree() && p.highest() > p.root.y+6 && matches!(p.life, Life::Rooted);
            let lost = if owner.is_some() { p.surface.bite(&mut p.cells, at, terrain.bite, p.species) } else { HashSet::new() };
            if !lost.is_empty() && p.juvenile.take().is_some() { p.cut = true; }
            let hinge = if was_tall { balance::damage(p, &lost, at) } else { None };
            let scraps = take_scraps(&mut p.cells, lost, p.species);
            let mut loose = Vec::new();
            let mut branches = Tissue::new();
            let rooted = matches!(p.life, Life::Rooted);
            if rooted && p.runner.is_some() {
                p.split_runner(terrain, at, &mut loose, &mut children);
            } else if rooted && hinge.is_none() {
                let mut detached = Tissue::new();
                p.prune(terrain, &mut detached);
                for piece in components(detached) {
                    if was_tall && piece.values().filter(|v| balance::woody(p.species, v.1)).count() > 8 {
                        branches.extend(piece);
                    } else {
                        loose.push(piece);
                    }
                }
            }
            loose.extend(components(scraps));
            if !loose.is_empty() {
                self.pending.push(fall::Falling::clippings(i, at, loose, p.species, &p.surface));
                p.surface.dirty = true;
                if hinge.is_none() && branches.is_empty() { p.surface.trim(&p.cells); }
            }
            if let Some(hinge) = hinge {
                breaks.push((i, hinge));
                continue;
            }
            if !rooted { continue; }
            if !branches.is_empty() {
                p.surface.dirty = true;
                let hinge = balance::chop(p, at);
                self.pending.push(fall::Falling::new(i, hinge, branches, p));
            }
            if was_tall && p.highest() <= p.root.y+6 {
                p.release_buds();
            }
            p.check_stalk();
            if p.seed && p.shoots.is_empty() { p.cut = true; }
        }
        let mut message = (!children.is_empty()).then(|| "Runner divided    /    Both rooted sections survived".to_owned());
        self.plants.extend(children);
        for (i, hinge) in breaks { message = Some(self.break_at(terrain, i, hinge)); }
        self.changed = true;
        message
    }

    #[cfg(test)]
    pub(super) fn register_for_test(&mut self, index: usize, id: Entity, terrain: &mut Terrain, palette: &facet::Palette) {
        let p = &mut self.plants[index];
        p.surface.entity = Some(id);
        p.surface.register(terrain, &p.surface.mesh(&p.cells, palette));
    }

    pub(super) fn falling(&self) -> bool { !self.pending.is_empty() || self.litter.falling() }

    // The sun travels along (0.47, -0.93, -0.47). Project onto a grid
    // perpendicular to the vertical traversal, sheared by half a cell per
    // layer. One ray has one winner. Break equal-density ties in the same
    // order as the original field stamps. Wood intercepts but earns nothing.
    fn sunlight(&mut self, terrain: &Terrain) {
        self.sky.clear();
        let mut rays = HashMap::new();
        let mut areas = vec![(0, 0); self.plants.len()];
        let mut lit = vec![0; self.plants.len()];
        for (i, plant) in self.plants.iter().enumerate() {
            let mut leaves = HashMap::new();
            let mut sample = |g: IVec3, (q, m): (i8, u8)| {
                let column = g.xz() + IVec2::new(1, -1) * g.y.div_euclid(2);
                let foliage = mat::is_foliage(m) && !balance::woody(plant.species, m);
                // Keep covered leaf area in the denominator, but remove it
                // from the sun and shade maps. A higher leaf can still win.
                let covered = terrain.sample(g).is_some_and(|(v, _)| v > 0);
                if foliage { *leaves.entry(column).or_insert(false) |= !covered; }
                if covered { return; }
                let height = self.sky.entry(g.xz()).or_insert(g.y);
                *height = (*height).max(g.y);
                let candidate = (g.y, q, std::cmp::Reverse(i), foliage);
                let top = rays.entry(column).or_insert(candidate);
                *top = (*top).max(candidate);
            };
            for (&g, &cell) in &plant.cells { sample(g, cell); }
            for piece in &plant.pieces {
                for (&g, &cell) in &piece.cells { sample(grid(piece.surface.point(g)), cell); }
            }
            areas[i] = (leaves.len(), leaves.values().filter(|&&open| open).count());
        }
        for (_, _, std::cmp::Reverse(i), foliage) in rays.into_values() {
            if foliage { lit[i] += 1; }
        }
        for (i, plant) in self.plants.iter_mut().enumerate() {
            plant.sense(terrain, &self.bed, &self.sky, lit[i], areas[i].0, areas[i].1);
        }
    }

    pub(super) fn daylight(&mut self, terrain: &Terrain, fraction: f32) {
        if self.changed { self.sunlight(terrain); }
        for plant in &mut self.plants { plant.collect(fraction); }
        self.changed = false;
    }

    pub(super) fn finish_litter(&mut self, terrain: &mut Terrain) {
        if self.litter.falling() {
            self.litter.finish(terrain, &mut self.bed, &mut self.retired);
            self.changed = true;
        }
    }

    // A windborne pioneer has a limited window to take a newly vacant
    // patch. It still needs stable soil, a light gap and water to germinate.
    fn recruit(&mut self, terrain: &Terrain, eye: Vec3) -> usize {
        let mut established = 0;
        self.gaps.retain_mut(|(root, nights)| {
            *nights -= 1;
            if let Some((site, _)) = soil(terrain, *root)
                && !self.bed.covered(site.xz())
                && (site.y - root.y).abs() <= 4
                && terrain.sample(site).is_some_and(|(_,m)| self.bed.water.supply(site.xz(),m) > 0.32)
                && world(site).xz().distance(eye.xz()) > 1.2
                && !self.plants.iter().any(|p| p.root.xz().distance_squared(site.xz()) < 16)
                && !self.sky.contains_key(&site.xz())
                && Specimen::exposure(terrain, &self.sky, world(site)) > 0.5
            {
                self.plants.push(Specimen::pioneer(site));
                established += 1;
                return false;
            }
            *nights > 0
        });
        established
    }

    pub(super) fn night(&mut self, terrain: &mut Terrain, eye: Vec3) -> String {
        let (mut trees, mut flowers) = (0, 0);
        let mut report = life::Report::default();
        self.finish_litter(terrain);
        self.bed.recharge(terrain, &self.plants, &self.sky, self.seed);
        self.bed.night(terrain, eye);
        self.nursery.begin();
        self.sunlight(terrain);
        for plant in &mut self.plants {
            // Give dry tissue a full night on the plant. A surviving
            // cutting sheds its browned tips even after it takes root.
            self.litter.shed(&mut plant.cells, &mut plant.surface);
            for part in &mut plant.pieces {
                self.litter.shed(&mut part.cells, &mut part.surface);
            }
            let smothered = matches!(plant.life, Life::Rooted) && plant.buried > 0.5;
            if plant.overnight(terrain, &self.sky, eye, &mut report, &mut self.bed) {
                if plant.is_tree() { trees += 1; } else { flowers += 1; }
            }
            if matches!(plant.life, Life::Rooted) && plant.runner.is_some() && plant.extend_runner(terrain, &self.bed, eye) {
                report.runners += 1;
            }
            self.nursery.reproduce(plant, terrain, self.seed);
            if smothered && matches!(plant.life, Life::Dead(0)) {
                self.gaps.push((plant.root, 24));
                report.smothered += 1;
            }
            if matches!(plant.life, Life::Dead(0 | 1)) {
                wood::rebalance(&mut plant.pieces, terrain, &self.bed, eye);
            }
        }
        // Retire both geometry and biological state. Compaction is safe
        // once no flying body still references a parent's index.
        if self.pending.is_empty() {
            self.plants.retain(|p| {
                if !p.retired() { return true; }
                self.retired.extend(p.surface.entity);
                self.retired.extend(p.pieces.iter().filter_map(|s| s.surface.entity));
                false
            });
        }
        report.recruits = self.recruit(terrain, eye)
            + self.nursery.germinate(&mut self.plants, &self.bed, terrain, &self.sky, eye, self.seed);
        report.scattered = self.nursery.scattered;
        self.litter.release(terrain, &self.plants, eye);
        self.changed = true;
        format!("Overnight    /    Trees growing   {trees}      Understory   {flowers}{}", report.summary())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle::{Jungle, Visit};
    use std::sync::{Arc, atomic::AtomicBool};
    use facet::{MeshSettings, Palette};

    fn plot() -> (Stand, Terrain) {
        let bed = Jungle { island: None, beds: Arc::new([vec![], vec![]]), calm: Arc::new(AtomicBool::new(true)) };
        let mut terrain = Terrain::new(Arc::new(bed), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for x in -1..=0 {
            for y in -1..=0 {
                for z in -1..=0 {
                    terrain.load_now(IVec3::new(x,y,z), &palette);
                }
            }
        }
        let mut stand = Stand::new(&[]);
        stand.plants.clear();
        (stand, terrain)
    }

    #[test]
    fn overlapping_leaves_credit_one_owner_and_a_gap_changes_only_future_income() {
        let (mut stand, terrain) = plot();
        let leaf = IVec3::Y * 4;
        for q in [80, 50] {
            let mut p = Specimen::pioneer(IVec3::ZERO);
            p.cells.insert(leaf, (q, 26));
            stand.plants.push(p);
        }
        stand.daylight(&terrain, 0.5);
        assert_eq!(stand.plants[0].light, 1.);
        assert_eq!(stand.plants[1].light, 0.);
        let earned = stand.plants[0].income;
        let shaded = stand.plants[1].income;
        assert!(earned > shaded);
        stand.plants[0].cells.clear();
        stand.changed = true;
        stand.daylight(&terrain, 0.5);
        assert_eq!(stand.plants[0].income, earned);
        assert_eq!(stand.plants[1].light, 1.);
        assert!((stand.plants[1].income - (earned + shaded)).abs() < 1e-6);
    }

    #[test]
    fn removing_one_crown_preserves_its_neighbor_and_sleep_preserves_excavations() {
        let (mut stand, mut terrain) = plot();
        let shared = IVec3::new(0,8,0);
        let mut tree = Specimen::pioneer(IVec3::ZERO);
        tree.species = 29;
        tree.seed = false;
        tree.reserve = 1.8; // The same reserve as an authored adult.
        for y in 0..=8 {
            let g = IVec3::Y*y;
            tree.cells.insert(g,(70,105));
        }
        let mut neighbor = Specimen::pioneer(IVec3::X*6);
        neighbor.cells.insert(shared,(30,26));
        stand.plants = vec![tree,neighbor];
        let pit = IVec3::new(14,-1,14);
        terrain.set_sample(pit,-63,mat::SOIL);
        let eye = Vec3::new(0.,1.8,5.);
        stand.fell(&mut terrain,0,eye);
        assert!(stand.plants[0].reserve < 1.8);
        assert_eq!(stand.plants[1].cells[&shared], (30,26));
        assert!(terrain.sample(shared).unwrap().0 < 0);
        assert_eq!(stand.plants[0].highest(),4);
        let mut visit = Visit::new(4);
        visit.advance(&mut stand, &terrain, super::super::SUNSET);
        assert_eq!(stand.plants[0].highest(),4);
        visit.dawn(&mut stand, &mut terrain, eye);
        assert!(stand.plants[0].highest()>4);
        assert_eq!(terrain.sample(pit),Some((-63,mat::SOIL)));
        assert_eq!(visit.day,2);
    }

    // A horizontal section of trunk with a leaf at the far end. Keep the
    // samples vertical in their own field so a world-space brush must rotate.
    fn log(stand: &mut Stand, reserve: f32, height: f32) {
        let mut cells = Tissue::new();
        for i in 0..=8 { cells.insert(IVec3::Y * i, (80, mat::PLANT_BARK)); }
        cells.insert(IVec3::Y * 9, (42, mat::PLANT_LEAF));
        let surface = Surface {
            pose: Transform::from_xyz(0., height, 0.).with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)),
            ..default()
        };
        stand.cutting(29, vec![Piece { cells, surface }], reserve, 1.);
    }

    #[test]
    fn severed_wood_needs_both_reserves_and_reachable_soil_to_root() {
        for (reserve, height, survives) in [(1.2, 0.25, true), (0.08, 0.25, false), (1.2, 1.25, false)] {
            let (mut stand, mut terrain) = plot();
            log(&mut stand, reserve, height);
            stand.plants[0].life = Life::Severed { site: None, progress: 0., vigor: 1.45 };
            let mut visit = Visit::new(4);
            let eye = Vec3::splat(6.);
            visit.dawn(&mut stand, &mut terrain, eye);
            let log = &stand.plants[0];
            assert!(matches!(log.life, Life::Severed { .. }) && log.hydration < 1.);
            assert!(terrain.sample(grid(Vec3::new(1., height, 0.))).unwrap().0 < 0);
            for _ in 0..7 {
                visit.dawn(&mut stand, &mut terrain, eye);
                // Inspect newly transferred wood before it starts rotting.
                if stand.plants.is_empty() { break; }
            }
            if survives {
                let plant = &stand.plants[0];
                assert!(matches!(plant.life, Life::Rooted));
                assert!(plant.highest() > 5 && !plant.shoots.is_empty());
                assert!(terrain.sample(IVec3::new(4,1,0)).unwrap().0 < 0);
                assert_eq!(plant.pieces[0].cells.len(), 10);
                let anchor = plant.root;
                terrain.set_sample(anchor, -70, mat::SOIL);
                stand.changed = true;
                for _ in 0..5 { visit.dawn(&mut stand, &mut terrain, eye); }
                assert!(matches!(stand.plants[0].life, Life::Dead(_)));
                assert_eq!(terrain.sample(anchor), Some((-70, mat::SOIL)));
            } else {
                assert!(stand.plants.is_empty());
                // The dry piece originally suspended at 1.25 m has to
                // come to rest on the soil before becoming terrain.
                let wood = IVec3::new(4,1,0);
                assert_eq!(terrain.sample(wood).unwrap().1, mat::WOOD);
                assert!(terrain.sample(wood.with_y(5)).unwrap().0 < 0);
                assert!(terrain.sculpt(Shape::Sphere { center: world(wood), radius: 0.52 }, Brush::Remove));
                assert!(terrain.sample(wood).unwrap().0 <= 0);
            }
        }
    }

    #[test]
    fn an_exhausted_bare_stump_cannot_regenerate_and_releases_its_field() {
        let (mut stand, mut terrain) = plot();
        let mut stump = Specimen::pioneer(IVec3::ZERO);
        stump.species = 29;
        stump.seed = false;
        stump.reserve = 0.09;
        for y in 0..=4 { stump.cells.insert(IVec3::Y * y, (70, mat::PLANT_BARK)); }
        stump.release_buds();
        assert!(stump.shoots.is_empty());
        stand.plants.push(stump);
        let eye = Vec3::splat(6.);
        let mut visit = Visit::new(4);
        for _ in 0..2 { visit.dawn(&mut stand, &mut terrain, eye); }
        assert!(matches!(stand.plants[0].life, Life::Dead(0)));
        let top = IVec3::Y * 4;
        assert!(terrain.sample(top).unwrap().0 < 0);
        for _ in 0..2 { visit.dawn(&mut stand, &mut terrain, eye); }
        assert!(stand.plants.is_empty());
        assert_eq!(terrain.sample(top), Some((70, mat::WOOD)));
    }

    #[test]
    fn a_bite_in_a_rotated_log_survives_death_and_world_transfer() {
        let (mut stand, mut terrain) = plot();
        log(&mut stand, 0.08, 0.25);
        let id = World::new().spawn_empty().id();
        let piece = &mut stand.plants[0].pieces[0];
        piece.surface.entity = Some(id);
        piece.surface.register(&mut terrain, &piece.surface.mesh(&piece.cells, &Palette::default()));
        let center = Vec3::new(1.,0.25,0.);
        let (owner, hit) = Stand::pick(&terrain, center + Vec3::Z, Vec3::NEG_Z, 1.5).unwrap();
        assert_eq!(owner, Some(id));
        let mut hits = vec![];
        terrain.capsule_contacts(hit + Vec3::Z * 0.02, hit + Vec3::Y * 0.4, 0.1, &mut hits);
        assert!(!hits.is_empty());
        stand.carve(&mut terrain, owner, hit);
        assert!(!stand.plants[0].pieces[0].cells.contains_key(&(IVec3::Y * 4)));
        let mut visit = Visit::new(4);
        for _ in 0..6 { visit.dawn(&mut stand, &mut terrain, Vec3::splat(6.)); }
        assert!(stand.plants.is_empty());
        assert!(terrain.sample(grid(center)).unwrap().0 < 0);
        assert_eq!(terrain.sample(IVec3::new(0,1,0)).unwrap().1, mat::WOOD);
        assert!(stand.retired.contains(&id));
    }

    #[test]
    fn a_seed_grown_star_can_flower_again_but_a_petal_cut_does_not_reset_it() {
        let (mut stand, mut terrain) = plot();
        stand.plants.push(Specimen::pioneer(IVec3::ZERO));
        let eye = Vec3::splat(5.);
        let mut visit = Visit::new(10);
        for _ in 0..12 {
            visit.dawn(&mut stand, &mut terrain, eye);
            if matches!(stand.plants[0].cycle, seeds::Cycle::Open(_)) { break; }
        }
        let petals = |p: &Specimen| p.cells.values().filter(|v| mat::is_bloom(v.1)).count();
        let full = petals(&stand.plants[0]);
        assert!(full > 4);
        let id = World::new().spawn_empty().id();
        stand.register_for_test(0, id, &mut terrain, &Palette::default());
        let tip = stand.plants[0].cells.iter().filter(|(_,v)| mat::is_bloom(v.1))
            .map(|(&g,_)| g).max_by_key(|g| (g.x, g.y, g.z)).unwrap();
        stand.carve(&mut terrain, Some(id), world(tip));
        let partial = petals(&stand.plants[0]);
        assert!(partial > 0 && partial < full);
        // A petal wound persists while this flower is open.
        for _ in 0..2 { visit.dawn(&mut stand, &mut terrain, eye); }
        assert_eq!(petals(&stand.plants[0]), partial);
        stand.carve(&mut terrain, Some(id), Vec3::Y);
        assert_eq!(petals(&stand.plants[0]), 0);
        assert!(stand.plants[0].flower_stage().is_some());
        for _ in 0..20 {
            visit.dawn(&mut stand, &mut terrain, eye);
            if petals(&stand.plants[0]) == full { break; }
        }
        assert_eq!(petals(&stand.plants[0]), full);
        assert_eq!(stand.plants.len(), 1);
    }

    #[test]
    fn a_cut_flower_needs_water_reserves_room_and_a_living_collar() {
        let (mut stand, mut terrain) = plot();
        let mut plant = Specimen::pioneer(IVec3::ZERO);
        plant.seed = false;
        for y in 0..=10 {
            plant.cells.insert(IVec3::Y*y,(60,if y < 8 { 25 } else { 95 }));
        }
        stand.plants.push(plant);
        let eye = Vec3::splat(5.);
        let id = World::new().spawn_empty().id();
        stand.register_for_test(0, id, &mut terrain, &Palette::default());
        stand.carve(&mut terrain, Some(id), Vec3::Y);
        let plant = &mut stand.plants[0];
        let original = plant.cells.clone();
        plant.light = 1.;
        plant.reserve = 2.;
        plant.water = 0.1;
        assert!(!plant.grow(&mut terrain, &stand.sky, eye));
        plant.water = 1.;
        plant.reserve = 0.1;
        assert!(!plant.grow(&mut terrain, &stand.sky, eye));
        plant.reserve = 2.;
        assert!(!plant.grow(&mut terrain, &stand.sky, Vec3::Y));
        assert_eq!(original,plant.cells);
        assert!(plant.grow(&mut terrain,&stand.sky,eye));
        assert!(plant.reserve < 1.9 && plant.highest() > 2 && plant.highest() < 8);
        stand.carve(&mut terrain, Some(id), Vec3::ZERO);
        let plant = &mut stand.plants[0];
        for _ in 0..6 { assert!(!plant.grow(&mut terrain,&stand.sky,eye)); }
        assert!(!plant.cells.values().any(|v| mat::is_bloom(v.1)));
    }

    #[test]
    fn removing_a_ripe_head_cancels_its_crop() {
        let (mut stand, mut terrain) = plot();
        let mut visit = Visit::new(4);
        let eye = Vec3::splat(6.);
        stand.plants.push(Specimen::pioneer(IVec3::ZERO));
        for _ in 0..20 {
            visit.dawn(&mut stand, &mut terrain, eye);
            if matches!(stand.plants[0].cycle, seeds::Cycle::Ripening(1)) { break; }
        }
        let plant = &mut stand.plants[0];
        assert!(matches!(plant.cycle, seeds::Cycle::Ripening(1)));
        plant.cells.retain(|_, v| !mat::is_bloom(v.1));
        plant.check_stalk();
        assert!(matches!(plant.cycle, seeds::Cycle::Ready));
        visit.dawn(&mut stand, &mut terrain, eye);
        assert_eq!(stand.nursery.scattered, 0);
    }

    #[test]
    fn seeds_survive_their_parent_and_wait_for_an_open_wet_site() {
        let (mut stand, mut terrain) = plot();
        let mut visit = Visit::new(4);
        let eye = Vec3::splat(6.);
        stand.plants.push(Specimen::pioneer(IVec3::ZERO));
        let mut open = false;
        let mut ripening = false;
        for _ in 0..20 {
            visit.dawn(&mut stand,&mut terrain,eye);
            open |= matches!(stand.plants[0].cycle, seeds::Cycle::Open(_));
            ripening |= matches!(stand.plants[0].cycle, seeds::Cycle::Ripening(_));
            if stand.nursery.scattered > 0 { break; }
        }
        assert!(open && ripening && stand.nursery.scattered > 0);
        assert!(stand.plants[0].cells.values().all(|v| !mat::is_bloom(v.1)));
        assert_eq!(stand.plants.len(),1);
        stand.plants.clear();
        stand.changed = true;
        for _ in 0..8 { visit.dawn(&mut stand,&mut terrain,eye); }
        assert!(!stand.plants.is_empty());
        assert!(stand.plants.iter().all(|p| p.root != IVec3::ZERO && p.species==5 && !p.cells.is_empty()));
    }

    #[test]
    fn a_stolon_must_root_before_a_cut_can_create_two_living_plants() {
        for nights in [8,10] {
            let (mut stand, mut terrain) = plot();
            let mut visit = Visit::new(4);
            let eye = Vec3::splat(6.);
            let mut plant = groundcover();
            plant.runner = Some(runner::Runner::new(plant.root));
            stand.plants.push(plant);
            for _ in 0..nights { visit.dawn(&mut stand,&mut terrain,eye); }
            let rooted = nights==10;
            let child = IVec3::X*8;
            assert!(stand.plants[0].cells.contains_key(&(child+IVec3::Y)));
            assert_eq!(stand.plants[0].runner.as_ref().unwrap().roots.contains(&child),rooted);
            let energy = stand.plants[0].reserve;
            let id = World::new().spawn_empty().id();
            stand.register_for_test(0,id,&mut terrain,&Palette::default());
            stand.carve(&mut terrain,Some(id),Vec3::new(1.25,0.25,0.));
            assert_eq!(stand.plants.len(), if rooted { 2 } else { 1 });
            assert!(!stand.plants[0].cells.contains_key(&(child+IVec3::Y)));
            assert!((energy-stand.plants.iter().map(|p|p.reserve).sum::<f32>()).abs()<1e-5);
            if rooted {
                assert_eq!(stand.plants[1].root,child);
                let size = stand.plants[1].cells.len();
                for _ in 0..6 { visit.dawn(&mut stand,&mut terrain,eye); }
                assert!(stand.plants[1].cells.len()>size);
                assert!(!stand.plants[0].cells.contains_key(&(IVec3::X*5+IVec3::Y)));
            } else {
                assert!(stand.falling());
            }
        }
    }

    fn groundcover() -> Specimen {
        let mut p = Specimen::pioneer(IVec3::ZERO);
        p.species = 15;
        p.seed = false;
        p.reserve = 1.8;
        for x in -1..=1 { p.cells.insert(IVec3::new(x,1,0), (60,mat::PLANT_LEAF)); }
        p
    }

    #[test]
    fn soil_blocks_direct_and_diffuse_light_only_where_it_covers_the_leaves() {
        let (mut stand, mut terrain) = plot();
        stand.plants.push(groundcover());
        for x in [0,1] { stand.bed.cover(&mut terrain, IVec2::X*x, 3., true); }
        stand.daylight(&terrain, 0.5);
        assert!((stand.plants[0].light - 1./3.).abs() < 1e-5);
        let earned = stand.plants[0].income;
        assert!(earned > 0.);
        stand.bed.cover(&mut terrain, IVec2::NEG_X, 3., true);
        stand.changed = true;
        stand.daylight(&terrain, 0.25);
        assert_eq!(stand.plants[0].light, 0.);
        assert_eq!(stand.plants[0].income, earned);
        terrain.set_sample(IVec3::Y, -64, 0);
        terrain.set_sample(IVec3::Y*2, -64, 0);
        terrain.set_sample(IVec3::Y*3, -64, 0);
        stand.changed = true;
        stand.daylight(&terrain, 0.25);
        assert!(stand.plants[0].income > earned);
    }

    #[test]
    fn shallow_litter_allows_recovery_but_deep_litter_opens_a_gap_for_a_new_seed() {
        for (depth, replacement) in [(0.68,false),(5.,true)] {
            let (mut stand, mut terrain) = plot();
            stand.plants.push(groundcover());
            for x in -1..=1 { stand.bed.cover(&mut terrain, IVec2::X*x, depth, true); }
            stand.daylight(&terrain, 0.);
            assert_eq!(stand.plants[0].light, 0.);
            let mut visit = Visit::new(4);
            let mut died = false;
            for _ in 0..20 {
                visit.dawn(&mut stand, &mut terrain, Vec3::splat(5.));
                died |= stand.plants.iter().any(|p| matches!(p.life,Life::Dead(_)));
            }
            assert_eq!(died, replacement);
            assert_eq!(stand.plants.len(), 1);
            let p = &stand.plants[0];
            assert_eq!(p.seed, replacement);
            assert!(p.light > 0. && !p.cells.is_empty());
        }
    }
}
