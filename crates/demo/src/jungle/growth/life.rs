//! Water and energy budgets for independent plants. A severed stem can
//! establish roots where its wood touches soil. Only dead tissue is baked
//! into the terrain, after the canopy has browned and shed its leaves.
use super::{Piece, Shoot, Sky, Specimen, Stand, Surface, Tissue, VOXEL, balance::woody, grid, radial, world};
use bevy::prelude::*;
use facet::{Terrain, mat};

#[derive(Clone, Copy, Debug)]
pub(super) enum Life {
    Rooted,
    Clipped,
    Severed { site: Option<IVec3>, progress: f32, vigor: f32 },
    Dead(u8),
}

#[derive(Default)]
pub(super) struct Report {
    pub smothered: usize,
    pub recruits: usize,
    pub scattered: usize,
    pub runners: usize,
    seeking: usize,
    rooted: usize,
    died: usize,
    absorbed: usize,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut message = String::new();
        for (n, label) in [(self.seeking,"rooting"), (self.rooted,"took root"), (self.died - self.smothered,"died"), (self.smothered,"smothered"), (self.runners,"runners"), (self.scattered,"dispersed"), (self.recruits,"sprouted"), (self.absorbed,"became deadwood")] {
            if n > 0 { message.push_str(&format!("     {n} {label}")); }
        }
        message
    }
}

impl Stand {
    // Keep the landed geometry and its collider through the green and
    // brown stages. A detached blade cannot draw on its former roots.
    pub(super) fn clippings(&mut self, species: usize, pieces: Vec<Piece>) {
        let root = grid(pieces[0].surface.pose.translation);
        self.plants.push(Specimen {
            species, seed: false, cut: true, pieces, reserve: 0., hydration: 0.,
            life: Life::Clipped, ..Specimen::pioneer(root)
        });
    }

    pub(super) fn cutting(&mut self, species: usize, pieces: Vec<Piece>, reserve: f32, hydration: f32) {
        let root = grid(pieces[0].surface.pose.translation);
        // Stable variation by origin, species and world seed. No reroll on
        // sleep, and changing another plant cannot advance this one's RNG.
        let mut h = self.seed ^ (root.x as u32).wrapping_mul(73856093)
            ^ (root.z as u32).wrapping_mul(19349663) ^ (species as u32).wrapping_mul(83492791);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        let vigor = 0.52 + 0.94 * (h >> 8) as f32 / 16777216.;
        self.plants.push(Specimen {
            species, seed: false, cut: true, pieces, reserve, hydration,
            life: Life::Severed { site: None, progress: 0., vigor },
            ..Specimen::pioneer(root)
        });
    }

    pub(in crate::jungle) fn inspect(&self, camera: &Transform) -> String {
        let forward = camera.forward().xz().normalize_or_zero();
        let close = self.plants.iter().filter(|p| !p.pieces.is_empty() || matches!(p.life, Life::Dead(_)))
            .filter_map(|p| {
                let delta = world(p.root) - camera.translation;
                let facing = delta.xz().normalize_or_zero().dot(forward);
                (delta.length() < 6. && facing > 0.65).then_some((delta.length() - 4. * facing, p))
            }).min_by(|a,b| a.0.total_cmp(&b.0));
        if let Some((score, log)) = close {
            if let Some(i) = self.target(camera) {
                let delta = world(self.plants[i].root) - camera.translation;
                if delta.length() - 4. * delta.xz().normalize_or_zero().dot(forward) < score {
                    return self.describe(i);
                }
            }
            return log.status();
        }
        self.target(camera).map(|i| self.describe(i)).unwrap_or_default()
    }
}

impl Specimen {
    pub(super) fn status(&self) -> String {
        let stage = match self.life {
            Life::Clipped => return "Fresh clippings    /    Drying".into(),
            Life::Severed { progress, .. } if progress > 0. => format!("Rooting {:.0}%", progress * 100.),
            Life::Severed { .. } => "Severed".into(),
            Life::Rooted => "Re-rooted".into(),
            Life::Dead(_) => return format!("{}    /    Dead    /    Decomposing", self.name()),
        };
        format!("{}    /    {stage}    Water {:.0}%    Reserve {:.0}%", self.name(), 100. * self.hydration,
            100. * (self.reserve + self.income).min(2.6) / 2.6)
    }

    // Search along the landing pose, including tilted or broken limbs. A leaf
    // touching dirt never qualifies. Prefer humus and a short gap to soil.
    fn contact(&self, terrain: &Terrain, bed: &super::bed::Bed) -> Option<(IVec3, Vec3, f32)> {
        let mut best = None;
        for part in &self.pieces {
            for (&g, &(q, m)) in &part.cells {
                if !woody(self.species, m) || q < 10 { continue; }
                let point = part.surface.point(g);
                let ground = terrain.generated_ground(point.x,point.z).map_or(0., |s| s.0);
                if point.y > ground+0.64 && !crate::jungle::outcrop::contains(grid(point)) { continue; }
                for depth in 0..=3 {
                    let soil = grid(point) - IVec3::Y * depth;
                    let Some((v, m)) = terrain.sample(soil) else { continue };
                    if v <= 0 { continue; }
                    if !mat::is_ground(m) { break; }
                    let supply = bed.water.supply(soil.xz(), m);
                    let quality = supply * (1. - (point.y - world(soil).y).max(0.) * 0.6);
                    let key = (quality.to_bits(), q, soil.x, soil.z, g.y, g.x, g.z);
                    if best.as_ref().is_none_or(|&(prev, _)| key > prev) {
                        best = Some((key, (soil, point, quality)));
                    }
                    break;
                }
            }
        }
        best.map(|(_, site)| site)
    }

    fn establish(&mut self, terrain: &mut Terrain, soil: IVec3, point: Vec3) {
        self.root = soil;
        self.life = Life::Rooted;
        self.hydration = 0.72;
        let heading = (soil.x as f32 * 1.17 + soil.z as f32 * 0.38).sin() * 3.;
        // New tissue grows in a level frame so gravitropism still points up.
        // The old wood keeps its exact orientation and shares the new roots.
        for turn in [0., 2.094, 4.189] {
            let tip = world(soil) + radial(heading + turn) * 0.64;
            self.stroke(terrain, point, tip, 0.235, 1., mat::PLANT_BARK);
        }
        let tip = point + Vec3::Y * 0.44;
        self.stroke(terrain, point, tip, 0.30, 1., mat::PLANT_BARK);
        self.shoots.push(Shoot { tip, heading, length: 0., limit: 5.2, branch: false });
    }

    fn severed_night(&mut self, terrain: &mut Terrain, eye: Vec3, report: &mut Report, bed: &super::bed::Bed) -> bool {
        let Life::Severed { site, progress, vigor } = self.life else { unreachable!() };
        let demand = (self.leaf_area / 5.).min(1.);
        self.hydration = (self.hydration - 0.19 - demand * (0.095 + self.light * 0.065)).max(0.);
        self.reserve = (self.reserve + self.income - 0.07).max(0.);
        self.income = 0.;
        let mut next = 0.;
        let mut at = None;
        if let Some((soil, point, quality)) = self.contact(terrain, bed)
            && self.reserve > 0.17 && self.hydration > 0.
        {
            let last = if site == Some(soil) { progress } else { 0. };
            // Well-fed stems can invest additional stored energy to finish
            // a root before the canopy exhausts their supply of water.
            let investment = ((self.reserve - 0.80).max(0.) * 0.15).min(0.05);
            let rate = 0.46 * vigor * quality * (0.55 + self.reserve * 0.55 + investment * 3.);
            next = (last + rate).min(1.);
            at = Some(soil);
            self.reserve -= 0.12 + investment;
            if next >= 1. && (eye.xz().distance(point.xz()) > 1.2 || (eye.y - point.y).abs() > 2.8) {
                self.establish(terrain, soil, point);
                report.rooted += 1;
                return true;
            }
        }
        self.life = Life::Severed { site: at, progress: next, vigor };
        if self.hydration <= 0. || self.reserve <= 0. {
            self.die(report);
        } else {
            self.wilt(1. - self.hydration);
            report.seeking += 1;
        }
        false
    }

    fn die(&mut self, report: &mut Report) {
        self.life = Life::Dead(0);
        self.shoots.clear();
        self.income = 0.;
        self.wilt(1.);
        report.died += 1;
    }

    fn wilt(&mut self, stress: f32) {
        let fade = |cells: &mut Tissue, surface: &mut Surface| {
            let Some(top) = cells.keys().map(|g| g.y).max() else { return };
            let base = cells.keys().map(|g| g.y).min().unwrap();
            let height = (top - base).max(1) as f32;
            for (&g, (_, m)) in cells {
                if woody(self.species, *m) || *m == mat::LITTER { continue; }
                let from_tip = (top - g.y) as f32 / height;
                if stress >= 1. || stress > 0.24 + from_tip * 1.45 {
                    *m = mat::LITTER;
                    surface.dirty = true;
                }
            }
        };
        fade(&mut self.cells, &mut self.surface);
        for p in &mut self.pieces { fade(&mut p.cells, &mut p.surface); }
    }

    pub(super) fn retired(&self) -> bool { matches!(self.life, Life::Dead(2..)) }

    pub(super) fn overnight(&mut self, terrain: &mut Terrain, sky: &Sky, eye: Vec3, report: &mut Report, bed: &mut super::bed::Bed) -> bool {
        match self.life {
            Life::Rooted => {
                self.hydration = (self.hydration + self.water * 0.65 - 0.23).clamp(0., 1.);
                if self.hydration <= 0. || self.reserve + self.income <= 0.05
                    || (self.cells.is_empty() && (!self.seed || self.cut)) {
                    self.die(report);
                    return false;
                }
                if self.hydration < 0.55 { self.wilt(1. - self.hydration); }
                self.grow(terrain, sky, eye)
            }
            Life::Clipped => {
                // The next shed pass routes leaves and flowers to the same
                // wet litter bed as a dead crown. Wood rots on its own clock.
                self.wilt(1.);
                self.life = Life::Dead(0);
                false
            }
            Life::Severed { .. } => self.severed_night(terrain, eye, report, bed),
            Life::Dead(0) => {
                // A leaf-only cutting has nothing left to transfer once
                // the litter solver owns the last of its fallen pieces.
                let shed = !self.pieces.is_empty() && self.cells.is_empty()
                    && self.pieces.iter().all(|part| part.cells.is_empty());
                self.life = Life::Dead(if shed { 2 } else { 1 });
                false
            }
            Life::Dead(1) => {
                // A player can still cut or dig under the bare branches.
                super::wood::rebalance(&mut self.pieces, terrain, bed, eye);
                let mut wood = Tissue::new();
                deposit(&self.cells, &self.surface, &mut wood);
                for part in &self.pieces { deposit(&part.cells, &part.surface, &mut wood); }
                // Avoid materializing a solid sample inside a sleeping player.
                if wood.keys().any(|&g| world(g).xz().distance(eye.xz()) < 0.57 && (world(g).y - eye.y).abs() < 2.) {
                    return false;
                }
                if !wood.is_empty() {
                    bed.bury(terrain, wood);
                    report.absorbed += 1;
                }
                self.life = Life::Dead(2);
                false
            }
            Life::Dead(_) => false,
        }
    }
}

// This is the only resampling of a plant onto the world lattice. Visit the
// eight closest grid points per wood sample, then interpolate in reverse so
// a rotated trunk has neither duplicate holes nor filled-in old wounds.
fn deposit(cells: &Tissue, surface: &Surface, wood: &mut Tissue) {
    let corner = |i: i32| IVec3::new(i & 1, (i >> 1) & 1, i >> 2);
    let inverse = surface.pose.rotation.inverse();
    let mut sites = std::collections::HashSet::new();
    for &g in cells.keys() {
        let base = (surface.point(g) / VOXEL).floor().as_ivec3();
        for i in 0..8 { sites.insert(base + corner(i)); }
    }
    for g in sites {
        let local = (surface.center + inverse * (world(g) - surface.pose.translation)) / VOXEL;
        let base = local.floor();
        let mut density = 0.;
        for i in 0..8 {
            let offset = corner(i);
            let src = base.as_ivec3() + offset;
            let weight = (Vec3::ONE - (local - base - offset.as_vec3()).abs()).element_product();
            let q = cells.get(&src).or_else(|| surface.air.get(&src)).map_or(-44, |v| v.0);
            density += weight * q as f32;
        }
        let q = density.round() as i8;
        if q > 0 {
            let entry = wood.entry(g).or_insert((q, mat::WOOD));
            entry.0 = entry.0.max(q);
        }
    }
}
