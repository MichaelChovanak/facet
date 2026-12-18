//! An island-scale test of authored routes and seeded habitats. The terrain
//! and plant competition share the same elevation samples. Only successful
//! plants become full marching-cubes fields.
mod flora;
mod sea;
pub(super) use sea::ocean;

use super::{Plant, VOXEL, catalog};
use bevy::prelude::*;
use facet::{
    Generator,
    field::{CHUNK, ChunkData, chunk_origin, quantize},
    mat,
};

const R: i32 = 256;
const WIDTH: i32 = R * 2 + 1;

// X, elevation, Z. Widen the path into a level landing at the two ruins.
const ROUTE: [Vec3; 7] = [
    Vec3::new(0., 1.1, 39.),
    Vec3::new(1., 1.65, 32.),
    Vec3::new(-1., 2.7, 22.),
    Vec3::new(0., 3.6, 14.),
    Vec3::new(-3., 4.7, 7.),
    Vec3::new(-10., 6.6, 3.),
    Vec3::new(-14., 8.6, -5.),
];
pub(super) const GATE: Vec3 = ROUTE[3];
pub(super) const COURT: Vec3 = ROUTE[6];

#[derive(Clone, Copy)]
struct Site {
    h: f32,
    mat: u8,
    clearance: f32,
}

const SEA: Site = Site { h: -4., mat: mat::SAND, clearance: 100. };

pub(super) struct Island {
    sites: Vec<Site>,
    seed: u32,
    pub seeds: Vec<IVec3>,
}

pub(super) fn hash(seed: u32, x: i32, z: i32) -> f32 {
    let mut a = seed ^ (x as u32).wrapping_mul(0x8da6b343) ^ (z as u32).wrapping_mul(0xd8163841);
    a = (a ^ (a >> 16)).wrapping_mul(0x7feb352d);
    a = (a ^ (a >> 15)).wrapping_mul(0x846ca68b);
    ((a ^ (a >> 16)) >> 8) as f32 / 16777216.
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn noise(seed: u32, p: Vec2, wavelength: f32) -> f32 {
    let v = p / wavelength;
    let cell = v.floor().as_ivec2();
    let uv = v - cell.as_vec2();
    let u = uv * uv * (3. - 2. * uv);
    let row = |y| hash(seed, cell.x, y).lerp(hash(seed, cell.x + 1, y), u.x);
    2. * row(cell.y).lerp(row(cell.y + 1), u.y) - 1.
}

// Closest point on the authored path. Negative clearance denotes the
// walkable corridor. Preserve both the grade and the view through the gate.
fn route(p: Vec2) -> (f32, f32) {
    let mut best = (f32::INFINITY, 0.);
    for w in ROUTE.windows(2) {
        let edge = w[1].xz() - w[0].xz();
        let t = ((p - w[0].xz()).dot(edge) / edge.length_squared()).clamp(0., 1.);
        let q = w[0].lerp(w[1], t);
        let d = p.distance(q.xz()) - 1.3;
        if d < best.0 {
            best = (d, q.y);
        }
    }
    for (site, r) in [(ROUTE[0], 3.6), (GATE, 4.8), (COURT, 5.8)] {
        let d = p.distance(site.xz()) - r;
        best.1 = best.1.lerp(site.y, 1. - smooth(-1.7, 2.3, d));
        best.0 = best.0.min(d);
    }
    best
}

fn land(seed: u32, p: Vec2) -> Site {
    let (clearance, road) = route(p);
    let broad = noise(seed, p, 19.);
    let rock = noise(seed ^ 61, p, 6.);
    let grain = noise(seed ^ 331, p, 1.8);
    let norm = (p / Vec2::new(54., 49.)).length();
    let coast = 1. - norm + 0.16 * broad + 0.053 * rock + 0.025 * grain;
    let inlet = 0.29 * (1. - smooth(0., 15., p.distance(Vec2::new(40., 13.))));
    let shore = coast - inlet;
    // Two high spines and a broken west headland. Warp the ridges rather
    // than moving the landmarks when the player chooses a new seed.
    let w = p + Vec2::new(5. * broad + 1.7 * rock, 4. * noise(seed ^ 507, p, 13.));
    let mut peaks: f32 = 0.;
    for (x, z, rx, rz, h) in [
        (-9., -24., 22., 23., 27.),
        (14., -19., 17., 25., 21.),
        (-34., 3., 16., 23., 13.),
        (29., -1., 12., 18., 10.),
    ] {
        let d = ((w - Vec2::new(x, z)) / Vec2::new(rx, rz)).length();
        peaks = peaks.max(h * (1. - d).max(0.).powf(1.12));
    }
    let shore_height = 15. * shore + 0.18 * grain;
    let ridge = peaks * (1. + 0.23 * rock + 0.105 * grain);
    let inland = 3.6 + 3. * broad + 1.2 * rock + 0.35 * grain + ridge;
    let mut h = shore_height.lerp(inland, smooth(0.05, 0.43, shore)).clamp(-4., 35.);
    let blend = smooth(0., 5., clearance);
    h = road.lerp(h, blend);
    let trail = clearance < -0.22 + grain * 0.25;
    let mat = if h < 1.15 || (p.distance(ROUTE[0].xz()) < 5.9 + grain && h < 1.6) {
        mat::SAND
    } else if trail {
        mat::BARE_SOIL
    } else if h > 12.5 + 2. * rock {
        mat::STONE
    } else if noise(seed ^ 302, p, 5.) + 0.25 * grain > 0.1 {
        mat::HUMUS
    } else {
        mat::SOIL
    };
    Site { h, mat, clearance }
}

impl Island {
    pub fn new(seed: u32) -> Self {
        let mut sites = Vec::with_capacity((WIDTH * WIDTH) as usize);
        for z in -R..=R {
            for x in -R..=R {
                sites.push(land(seed, Vec2::new(x as f32, z as f32) * VOXEL));
            }
        }
        let mut island = Self { sites, seed, seeds: vec![] };
        for z in -R + 1..R {
            for x in -R + 1..R {
                let v = IVec2::new(x, z);
                let site = island.at(v);
                if site.h > 1.2 && site.clearance > 0. {
                    let grade = island.slope(v);
                    if grade > 0.85 {
                        island.sites[Self::idx(v)].mat = mat::STONE;
                    } else if grade > 0.55 {
                        island.sites[Self::idx(v)].mat = mat::GRAVEL;
                    }
                }
            }
        }
        island
    }

    fn idx(v: IVec2) -> usize {
        ((v.y + R) * WIDTH + v.x + R) as usize
    }
    fn at(&self, v: IVec2) -> Site {
        if v.abs().max_element() > R { SEA } else { self.sites[Self::idx(v)] }
    }
    fn slope(&self, v: IVec2) -> f32 {
        let rise = |d| self.at(v + d).h - self.at(v - d).h;
        Vec2::new(rise(IVec2::X), rise(IVec2::Y)).length() / (2. * VOXEL)
    }

    pub fn walkable(&self, p: Vec3) -> bool {
        self.at((p.xz() / VOXEL).round().as_ivec2()).h > 0.08
    }

    pub fn start(&self, view: u8) -> Transform {
        match view {
            1 => Transform::from_xyz(23., 60., 94.).looking_at(Vec3::new(-2., 2., 10.), Vec3::Y),
            2 => Transform::from_xyz(-0.4, 4.2, 28.).looking_at(GATE + Vec3::Y * 4.55, Vec3::Y),
            3 => Transform::from_xyz(4., 131., 22.).looking_at(Vec3::ZERO, Vec3::Y),
            5 => Transform::from_xyz(-8., 12.6, 4.).looking_at(COURT + Vec3::Y * 2., Vec3::Y),
            7 => Transform::from_xyz(26., 15., 48.).looking_at(Vec3::new(14., 9., 26.), Vec3::Y),
            8 => Transform::from_xyz(-45., 12., 44.).looking_at(Vec3::new(-27., 9., 25.), Vec3::Y),
            9 => Transform::from_xyz(58., 11.5, -5.).looking_at(Vec3::new(37., 9., -11.), Vec3::Y),
            _ => {
                Transform::from_translation(ROUTE[0] + 1.85 * Vec3::Y).looking_at(GATE + Vec3::Y * 3.6, Vec3::Y)
            }
        }
    }

    pub fn plants(&mut self) -> Vec<Plant> {
        let catalogue = catalog(32);
        let (adults, seeds) = self.establish();
        self.seeds = seeds;
        super::place(&catalogue, adults, self.seed)
    }
}

// The two ruins are signed fields, so the regular terrain brush also cuts
// the masonry. Distances are positive inside. All dimensions are in metres.
fn ruin(p: Vec3, gate: bool) -> (f32, u8) {
    let p = if gate { p - GATE } else { p - COURT };
    let y = p.y;
    let mut best = (-10., mat::STONE);
    let mut block = |center: Vec3, extent: Vec3, m| {
        let d = (extent - (p - center).abs()).min_element();
        if d > best.0 {
            best = (d, m);
        }
    };
    let gold = mat::BRICK;
    if gate {
        for side in [-1., 1.] {
            let pier = Vec3::X * side * 2.95;
            block(pier + Vec3::Y * 3.05, Vec3::new(0.85, 3.25, 0.88), mat::STONE);
            for (y, w, h, m) in [
                (0.55, 1.23, 0.62, mat::SUBSOIL),
                (1.35, 1.06, 0.16, gold),
                (5.42, 1., 0.20, gold),
                (5.98, 1.16, 0.37, mat::SUBSOIL),
                (6.57, 1.42, 0.26, mat::STONE),
            ] {
                block(pier + Vec3::Y * y, Vec3::new(w, h, w), m);
            }
        }
        block(Vec3::Y * 7.15, Vec3::new(4.9, 0.42, 1.05), mat::STONE);
        block(Vec3::Y * 7.65, Vec3::new(5.2, 0.15, 1.2), mat::SUBSOIL);
        block(Vec3::Y * 7.96, Vec3::new(2.5, 0.22, 0.8), mat::STONE);
        let ring = (0.3 - (p.xy().distance(Vec2::new(0., 8.92)) - 1.16).abs()).min(0.38 - p.z.abs());
        if ring > best.0 {
            best = (ring, gold);
        }
    } else {
        let r = p.xz().length();
        let base = (3.3 - r).min(0.32 - y).min(y + 0.25);
        for i in 0..6 {
            let a = i as f32 * std::f32::consts::FRAC_PI_3;
            let h = if i == 0 || i == 5 { 1.25 } else { 4.45 };
            let center = Vec3::new(a.sin(), 0., a.cos()) * 4.05;
            block(center + Vec3::Y * (h * 0.5), Vec3::new(0.55, h * 0.5 + 0.16, 0.55), mat::STONE);
            block(center + Vec3::Y * h, Vec3::new(0.76, 0.2, 0.76), gold);
        }
        block(Vec3::Y * 1.6, Vec3::new(0.74, 1.85, 0.74), mat::STONE);
        block(Vec3::Y * 3.6, Vec3::new(0.98, 0.29, 0.98), gold);
        // A broken arc of columns frames the same sun disk as the gate.
        let disk = Vec2::new(0.76 * p.x - 0.65 * p.z, y - 5.23);
        let ring = (0.3 - (disk.length() - 1.18).abs()).min(0.34 - (0.65 * p.x + 0.76 * p.z).abs());
        if ring > best.0 {
            best = (ring, gold);
        }
        if base > best.0 {
            best = (base, mat::SUBSOIL);
        }
    }
    best
}

impl Generator for Island {
    fn ground(&self, x: f32, z: f32) -> Option<(f32, u8)> {
        let site = self.at((Vec2::new(x, z) / VOXEL).round().as_ivec2());
        Some((site.h, site.mat))
    }

    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        let origin = chunk_origin(chunk);
        let mut data = ChunkData::air();
        for z in 0..=CHUNK {
            for x in 0..=CHUNK {
                let g = origin + IVec3::new(x, 0, z);
                let site = self.at(g.xz());
                let p = g.as_vec3() * voxel;
                let gate = (p - GATE).xz().abs().cmplt(Vec2::new(5.9, 2.1)).all();
                let court = (p - COURT).xz().abs().max_element() < 5.6;
                let ceiling = if gate || court { site.h.max(16.) } else { site.h };
                if p.y > ceiling + 2. * voxel {
                    continue;
                }
                for y in 0..=CHUNK {
                    let p = p + Vec3::Y * (y as f32 * voxel);
                    if p.y > ceiling + 2. * voxel {
                        break;
                    }
                    let depth = site.h - p.y;
                    let mut m = if depth > 1. { mat::STONE } else { site.mat };
                    let mut distance = depth;
                    if (gate || court) && p.y >= site.h - 0.5 {
                        let (d, material) = ruin(p, gate);
                        if d > distance {
                            distance = d;
                            m = material;
                        }
                    }
                    data.set(IVec3::new(x, y, z), quantize(distance / voxel), m);
                }
            }
        }
        data.compact()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Stand, Visit};
    use super::*;
    use facet::{MeshSettings, Palette, Terrain};
    use std::sync::Arc;

    #[test]
    fn seeds_change_the_coast_and_plant_communities_without_moving_the_route() {
        let a = Island::new(7);
        let b = Island::new(51);
        let (adults, seeds) = a.establish();
        assert_eq!((adults.clone(), seeds.clone()), a.establish());
        assert_ne!(adults, b.establish().0);
        assert!(adults.len() > 180 && seeds.len() > 4);
        assert!(adults.iter().all(|(_, g)| a.at(g.xz()).clearance >= 0.45));
        let changes = a.sites.iter().zip(&b.sites).filter(|(a, b)| (a.h > 0.) != (b.h > 0.)).count();
        assert!(changes > 1000);
        for map in [&a, &b] {
            for q in ROUTE {
                let h = map.ground(q.x, q.z).unwrap().0;
                assert!((h - q.y).abs() < 0.07);
            }
            assert!(map.sites.iter().any(|s| s.h > 20.));
        }
    }

    #[test]
    fn blue_spires_are_scattered_among_other_trees() {
        for seed in [7, 51] {
            let (adults, _) = Island::new(seed).establish();
            let trees = adults.iter().filter(|(sp, _)| *sp >= 25).count();
            let spires: Vec<_> = adults
                .iter()
                .filter(|(sp, _)| *sp == super::super::SPIRE)
                .map(|(_, p)| p.xz().as_vec2() * VOXEL)
                .collect();
            let pairs: usize = spires
                .iter()
                .enumerate()
                .map(|(i, p)| spires[..i].iter().filter(|q| p.distance(**q) < 12.).count())
                .sum();
            assert!(trees > 45 && spires.len() >= 4 && spires.len() * 4 < trees);
            assert!(pairs * 2 < spires.len());
        }
    }

    #[test]
    #[ignore = "loads the authored catalogue and walks the rendered collision meshes"]
    fn landing_to_court_is_walkable_without_flight_or_jumping() {
        for seed in [7, 51] {
            let mut map = Island::new(seed);
            let plants = map.plants();
            let map = Arc::new(map);
            let mut terrain = Terrain::new(map.clone(), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
            let palette = Palette::default();
            for z in -2..=5 {
                for x in -3..=1 {
                    for y in -1..=1 {
                        terrain.load_now(IVec3::new(x, y, z), &palette);
                    }
                }
            }
            let mut stand = Stand::plant(&plants, Some(&map.seeds));
            let mut entities = World::new();
            for (i, p) in plants.iter().enumerate() {
                let point = p.root.as_vec3() * VOXEL;
                if route(point.xz()).0 < 5. {
                    stand.register_for_test(i, entities.spawn_empty().id(), &mut terrain, &palette);
                }
            }
            let mut view = map.start(4);
            let mut visit = Visit::new(4);
            let mut keys = ButtonInput::default();
            keys.press(KeyCode::KeyW);
            for target in &ROUTE[1..] {
                let radius = if *target == COURT { 3.7 } else { 0.45 };
                for _ in 0..350 {
                    let delta = (*target - view.translation).with_y(0.);
                    if delta.length() < radius {
                        break;
                    }
                    view.look_to(delta, Vec3::Y);
                    visit.walk(&mut view, &keys, &terrain, 1. / 60., Some(&map));
                }
                assert!(
                    view.translation.xz().distance(target.xz()) < radius,
                    "seed {seed} stalled at {:?} going to {target:?}",
                    view.translation
                );
            }
            assert!(view.translation.distance(COURT) < 5.);
        }
    }
}
