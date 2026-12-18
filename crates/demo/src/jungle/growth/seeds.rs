//! Reproduction advances once per dawn. A seed keeps its species and
//! landing site through dry or shaded nights, even if the parent is cut.
mod flight;
pub(in crate::jungle) use flight::disperse;

use super::{
    Life, Plant, Specimen, VOXEL,
    bed::Bed,
    flower, grid, radial,
    seedling::{Pattern, Seedling},
    soil, world,
};
use crate::jungle::island::hash;
use bevy::prelude::*;
use facet::{Terrain, mat};
use std::sync::Arc;

#[derive(Default, Clone, Copy)]
pub(super) enum Cycle {
    #[default]
    Ready,
    Open(u8),
    Ripening(u8),
    Rest(u8),
    Bearing(u8),
}

impl Cycle {
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Open(_) => Some("In bloom"),
            Self::Ripening(_) => Some("Seed head"),
            Self::Rest(_) => Some("Resting"),
            _ => None,
        }
    }
}

struct Seed {
    site: IVec3,
    species: usize,
    wait: u8,
    remaining: u8,
}

pub(super) struct Nursery {
    bank: Vec<Seed>,
    flights: Vec<flight::Flight>,
    patterns: Vec<Arc<Pattern>>,
    night: u32,
    island: bool,
    capacity: usize,
    pub scattered: usize,
}

impl Nursery {
    pub fn new(bed: &[Plant], island: bool) -> Self {
        let mut patterns: Vec<Arc<Pattern>> = vec![];
        for p in bed {
            if !patterns.iter().any(|a| Arc::ptr_eq(&a.source.samples, &p.samples)) {
                patterns.push(Arc::new(Pattern::new(p.clone())));
            }
        }
        Self {
            bank: vec![],
            flights: vec![],
            patterns,
            night: 0,
            island,
            capacity: if island { 820 } else { 250 },
            scattered: 0,
        }
    }

    pub fn begin(&mut self) {
        self.flights.clear();
        self.scattered = 0;
        self.night += 1;
    }

    pub fn nearby(&self, site: IVec2) -> usize {
        self.bank.iter().filter(|s| s.site.xz().distance_squared(site) <= 16).count()
    }

    // A seed head can be cut before release. Open flowers and ripe pods
    // still age through a drought, but only a healthy parent funds seeds.
    pub fn reproduce(&mut self, plant: &mut Specimen, terrain: &Terrain, seed: u32) {
        if !matches!(plant.life, Life::Rooted)
            || plant.runner.is_some()
            || plant.juvenile.is_some()
            || plant.cells.is_empty()
            || (plant.is_tree() && plant.cut && plant.highest() < plant.root.y + 20)
        {
            return;
        }
        let salt = seed ^ self.night.wrapping_mul(0x9e3779b9);
        let roll = hash(salt, plant.root.x, plant.root.z);
        let fit = plant.reserve >= 0.55
            && plant.water >= 0.30
            && plant.hydration >= 0.52
            && plant.leaf_area > 0.
            && plant.buried < 0.55;
        let species = plant.species;
        let flowering = flower::flowering(species);
        use Cycle::*;
        match plant.cycle {
            Rest(n) if n > 1 => {
                plant.cycle = Rest(n - 1);
                return;
            }
            Rest(_) => {
                plant.cycle = Ready;
                plant.check_stalk();
                return;
            }
            Open(_) | Ripening(_) if !plant.cells.values().any(|v| mat::is_bloom(v.1)) => {
                plant.cycle = Ready;
                return;
            }
            Open(n) if n > 1 => {
                plant.cycle = Open(n - 1);
                return;
            }
            Open(_) => {
                plant.cycle = if plant.set_seed() { Ripening(2) } else { Rest(4) };
                return;
            }
            Ripening(n) if n > 1 => {
                plant.cycle = Ripening(n - 1);
                return;
            }
            Ripening(_) => {
                plant.cycle = Rest(3 + (roll * 5.) as u8);
            }
            Ready if flowering => {
                if plant.flower_stage().is_none() && plant.cells.values().any(|v| mat::is_bloom(v.1)) {
                    plant.remember_flower();
                    if plant.flower.is_some() {
                        plant.cycle = Open(3 + (roll * 4.) as u8);
                    }
                }
                return;
            }
            Ready => {
                plant.cycle = Bearing(5 + (roll * 15.) as u8);
                return;
            }
            Bearing(n) if n > 1 => {
                plant.cycle = Bearing(n - 1);
                return;
            }
            Bearing(_) => {
                plant.cycle = Bearing(14 + (roll * 18.) as u8);
            }
        }

        // Start at actual reproductive tissue. A severed palm or a shaded
        // leafless stump cannot scatter offspring from its former crown.
        let source = plant
            .cells
            .iter()
            .filter(|(_, (_, m))| {
                if flowering || matches!(species, 25 | 26 | 27 | 31 | 32) {
                    mat::is_bloom(*m)
                } else {
                    mat::is_foliage(*m)
                }
            })
            .map(|(&p, _)| p)
            .max_by_key(|p| (p.y, p.z, p.x));
        if let Some(g) = source
            && fit
        {
            plant.reserve -= 0.32;
            self.scatter(species, g, plant.root, terrain, salt);
        }
        if flowering {
            for (_, m) in plant.cells.values_mut() {
                if mat::is_bloom(*m) {
                    *m = mat::LITTER;
                }
            }
            plant.surface.dirty = true;
        }
    }

    fn scatter(&mut self, species: usize, head: IVec3, root: IVec3, terrain: &Terrain, salt: u32) {
        let wind = hash(salt, 0, 0) * std::f32::consts::TAU;
        let height = ((head.y - root.y) as f32 * VOXEL).max(0.5);
        let fruit = matches!(species, 25 | 26 | 27 | 31 | 32);
        let spores = matches!(species, 9..=12);
        let count = if fruit {
            2
        } else if species == flower::CORAL_STAR || spores {
            5
        } else {
            3
        };
        for i in 0..count {
            if self.bank.len() >= self.capacity * 4 {
                break;
            }
            let random = |stream: u32| hash(salt ^ stream, root.x + i * 31, root.z);
            let angle = wind + (random(3) - 0.5) * if fruit { std::f32::consts::TAU } else { 3.9 };
            let range = if fruit {
                0.5 + random(7) * 2.2
            } else {
                (1.6 + 2.6 * height.sqrt()) * (0.5 + 1.16 * random(7)) * if spores { 1.45 } else { 1. }
            };
            let end = grid(world(head) + radial(angle) * range);
            let Some((mut site, mut h)) = soil(terrain, end) else { continue };
            let impact = world(site).with_y(h + 0.1);
            if h > world(head).y + 0.3 {
                continue;
            }
            // Heavy fruit rolls down the steepest neighboring slope.
            if fruit {
                for _ in 0..8 {
                    let Some((next, y)) = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
                        .into_iter()
                        .filter_map(|d| soil(terrain, site + d))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                    else {
                        break;
                    };
                    if h - y < 0.035 {
                        break;
                    }
                    site = next;
                    h = y;
                }
            }
            if h < 0. || self.bank.iter().any(|s| s.site.xz() == site.xz()) {
                continue;
            }
            self.flights.push(flight::Flight {
                start: world(head),
                impact,
                end: world(site).with_y(h),
                fruit,
                age: -0.14 * random(13),
            });
            self.bank.push(Seed { site, species, wait: 1 + (random(11) * 3.) as u8, remaining: 20 });
            self.scattered += 1;
        }
    }

    pub fn germinate(
        &mut self,
        plants: &mut Vec<Specimen>,
        bed: &Bed,
        terrain: &Terrain,
        sky: &super::Sky,
        eye: Vec3,
        seed: u32,
    ) -> usize {
        let mut sprouts = 0;
        self.bank.retain_mut(|s| {
            if s.wait > 0 {
                s.wait -= 1;
                return true;
            }
            s.remaining -= 1;
            if s.remaining == 0 {
                return false;
            }
            let xz = s.site.xz();
            let shade_tolerant = matches!(s.species, 9..=12);
            if plants.len() >= self.capacity
                || sprouts >= 6
                || bed.covered(xz)
                || (!shade_tolerant && sky.contains_key(&xz))
                || world(s.site).xz().distance(eye.xz()) < 1.2
            {
                return true;
            }
            let Some((site, h)) = soil(terrain, s.site) else { return false };
            if (site.y - s.site.y).abs() > 3 || h < 0. {
                return false;
            }
            let Some((_, m)) = terrain.sample(site) else { return false };
            if matches!(m, mat::STONE | mat::GRAVEL | mat::LITTER) {
                return true;
            }
            if self.island && (h < 0.5 || m == mat::BARE_SOIL) {
                return true;
            }
            let tree = s.species >= 25;
            let exposure = Specimen::exposure(terrain, sky, world(site));
            // Fern spores need a sheltered understory. Leave sunny gaps
            // to the light-demanding pioneers and canopy seedlings.
            if shade_tolerant && exposure > 0.92 {
                return true;
            }
            let spacing = if tree {
                6.
            } else if matches!(s.species, 13 | 14 | 16) {
                1.
            } else {
                2.5
            };
            if bed.water.supply(xz, m) < if shade_tolerant { 0.55 } else { 0.38 }
                || exposure < if shade_tolerant { 0.43 } else { 0.68 }
                || plants.iter().any(|p| {
                    let gap: f32 = if tree && !p.is_tree() { 1.4 } else { spacing };
                    matches!(p.life, Life::Rooted)
                        && (p.root.xz().distance_squared(xz) as f32) * VOXEL * VOXEL < gap * gap
                })
            {
                return true;
            }
            let mut forms = self.patterns.iter().filter(|f| f.source.species == s.species);
            let count = forms.clone().count();
            let index = (hash(seed, xz.x, xz.y) * count as f32) as usize;
            if let Some(pattern) = forms.nth(index) {
                if let Some(plant) = Seedling::sprout(pattern.clone(), site, terrain, eye) {
                    plants.push(plant);
                } else {
                    return true;
                }
            } else if s.species == flower::CORAL_STAR {
                plants.push(Specimen::pioneer(site));
            } else {
                return false;
            }
            sprouts += 1;
            false
        });
        sprouts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle::growth::{Sky, Stand, bed::Bed};
    use facet::{MeshSettings, Palette, generate::Flat};

    fn terrain() -> Terrain {
        let mut terrain = Terrain::new(
            Arc::new(Flat { height: 0.08 }),
            MeshSettings { voxel_size: VOXEL, interpolation: 1. },
        );
        let palette = Palette::default();
        for z in -1..=0 {
            for x in -1..=0 {
                for y in -1..=1 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        terrain
    }

    #[test]
    fn seed_bank_waits_for_light_and_rejects_buried_or_expired_seeds() {
        let mut terrain = terrain();
        let mut bed = Bed::default();
        let mut nursery = Nursery::new(&[], false);
        let site = IVec3::ZERO;
        let mut sky = Sky::from([(site.xz(), 10)]);
        let mut plants = vec![];
        let eye = Vec3::splat(5.);
        let seed = || Seed { site, species: 5, wait: 0, remaining: 6 };
        nursery.bank.push(seed());
        assert_eq!(nursery.germinate(&mut plants, &bed, &terrain, &sky, eye, 7), 0);
        sky.clear();
        assert_eq!(nursery.germinate(&mut plants, &bed, &terrain, &sky, eye, 7), 1);
        plants.clear();
        nursery.bank.push(seed());
        bed.cover(&mut terrain, site.xz(), 3., true);
        for _ in 0..8 {
            assert_eq!(nursery.germinate(&mut plants, &bed, &terrain, &sky, eye, 7), 0);
        }
        assert!(nursery.bank.is_empty());
    }

    #[test]
    fn equal_seed_and_weather_repeat_the_same_seed_rain() {
        let terrain = terrain();
        let pattern = |salt| {
            let mut nursery = Nursery::new(&[], false);
            nursery.scatter(5, IVec3::Y * 10, IVec3::ZERO, &terrain, salt);
            nursery.bank.iter().map(|s| (s.site, s.wait)).collect::<Vec<_>>()
        };
        assert!(!pattern(7).is_empty());
        assert_eq!(pattern(7), pattern(7));
        assert_ne!(pattern(7), pattern(51));
    }

    #[test]
    #[ignore = "loads the authored plant catalogue"]
    fn palm_seed_builds_a_connected_palm_and_can_itself_bear_fruit() {
        let mut terrain = terrain();
        let mut source = crate::jungle::catalog(32)[24].clone();
        source.species = 25;
        let full = Specimen::new(&source).cells.len();
        let mut stand = Stand::plant(&[source], None);
        stand.plants.clear();
        stand.nursery.bank.push(Seed { site: IVec3::ZERO, species: 25, wait: 0, remaining: 20 });
        let eye = Vec3::splat(7.);
        let step = |stand: &mut Stand, terrain: &mut Terrain| {
            stand.daylight(terrain, 1.);
            stand.night(terrain, eye);
        };
        step(&mut stand, &mut terrain);
        assert_eq!(stand.plants.len(), 1);
        assert!(stand.plants[0].cells.len() < full / 4);
        for _ in 0..70 {
            step(&mut stand, &mut terrain);
            if stand.nursery.scattered > 0 {
                break;
            }
        }
        let palm = &mut stand.plants[0];
        assert_eq!(palm.species, 25);
        assert!(palm.juvenile.is_none());
        assert_eq!(palm.cells.len(), full);
        let mut detached = super::super::Tissue::new();
        palm.prune(&terrain, &mut detached);
        assert!(detached.is_empty());
        assert!(stand.nursery.scattered > 0 && stand.nursery.bank.iter().all(|s| s.species == 25));
    }
}
