//! Slumping foliage. Keep the original surface through release. Every dry
//! density sample contributes volume at impact, then neighboring columns
//! exchange material until the slopes can hold it. Height is in grid units.
use super::{Life, Specimen, Surface, Tissue, VOXEL, balance::woody, bed::Bed, field::Owned, grid, soil};
use crate::jungle::{Replay, Visit};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use facet::{Palette, Terrain, mat, terrain::TerrainMaterial};
use std::collections::{HashMap, HashSet};

const STEP: f32 = 1. / 15.;
const AROUND: [IVec2; 8] = [
    IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y,
    IVec2::ONE, IVec2::NEG_ONE, IVec2::new(1, -1), IVec2::new(-1, 1),
];

// Neighboring points release together. A small difference in release time
// lets the high side fold over the low side instead of dropping as a slab.
fn delay(p: Vec3) -> f32 {
    0.32 + 0.14 * (p.x * 1.35 + p.z * 0.71).sin() + 0.12 * (p.z * 1.7 - p.x).cos()
}

fn drift(p: Vec3) -> Vec3 {
    Vec3::new((p.z + p.x * 0.6).sin(), 0., (p.x - 0.72 * p.z).sin()) * 0.23
}

struct Mass {
    cells: Tissue,
    surface: Surface,
    mesh: Handle<Mesh>,
    rest: Vec<Vec3>,
}

impl Mass {
    fn draw(&mut self, t: f32, commands: &mut Commands, meshes: &mut Assets<Mesh>,
        palette: &Palette, material: &TerrainMaterial) {
        if self.surface.entity.is_none() {
            let mesh = self.surface.mesh(&self.cells, palette);
            let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
            self.rest = v.iter().map(|&p| self.surface.pose.transform_point(p.into())).collect();
            self.mesh = meshes.add(mesh);
            self.surface.entity = Some(commands.spawn((
                Owned, Mesh3d(self.mesh.clone()), MeshMaterial3d(material.0.clone()), Transform::IDENTITY,
            )).id());
        }
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else { return };
        let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else { return };
        for (xyz, &p) in v.iter_mut().zip(&self.rest) {
            let time = (t - delay(p)).max(0.);
            let fall = 2. * time * time;
            *xyz = (p - Vec3::Y * fall + drift(p) * fall.min(1.)).to_array();
        }
        mesh.compute_flat_normals();
    }
}

#[derive(Default)]
pub(super) struct Litter {
    masses: Vec<Mass>,
    blocked: HashSet<IVec2>,
    impacts: Vec<Impact>,
    tiles: Vec<Tile>,
    index: HashMap<IVec2, usize>,
    time: f32,
    tick: u32,
    end: f32,
}

struct Impact {
    time: f32,
    site: IVec2,
    volume: f32,
}

struct Tile {
    site: IVec2,
    floor: f32,
    depth: f32,
    drawn: f32,
    slope: f32,
}

impl Litter {
    pub fn falling(&self) -> bool { !self.masses.is_empty() }

    pub fn shed(&mut self, cells: &mut Tissue, surface: &mut Surface) {
        let mut dry = Tissue::new();
        cells.retain(|&g, cell| {
            if cell.1 != mat::LITTER { return true; }
            dry.insert(g, *cell);
            false
        });
        if dry.is_empty() { return; }
        let mut skin = Surface { center: surface.center, pose: surface.pose, air: surface.air.clone(), ..default() };
        for &g in dry.keys() {
            if let Some(bend) = surface.bent.remove(&g) { skin.bent.insert(g, bend); }
        }
        skin.trim(&dry);
        self.masses.push(Mass { cells: dry, surface: skin, mesh: default(), rest: vec![] });
        surface.dirty = true;
        surface.trim(cells);
    }

    pub fn release(&mut self, terrain: &Terrain, plants: &[Specimen], eye: Vec3) {
        if !self.falling() { return; }
        // Only standing, rooted stems reserve their footprint. Detached
        // wood can be buried both before and after its terrain transfer.
        for plant in plants.iter().filter(|p| matches!(p.life, Life::Rooted)) {
            for (&g, &(_, m)) in &plant.cells {
                if g.y <= plant.root.y + 5 && woody(plant.species, m) { self.blocked.insert(g.xz()); }
            }
        }
        if soil(terrain, grid(eye)).is_some_and(|(_, h)| eye.y - h < 3.5) {
            for x in -2..=2 { for z in -2..=2 { self.blocked.insert(grid(eye).xz() + IVec2::new(x,z)); } }
        }
        for piece in &self.masses {
            for (&g, &(q, _)) in &piece.cells {
                let p = piece.surface.point(g);
                let mut site = grid(p + drift(p));
                let floor = soil(terrain, site).map_or(0., |(_, h)| h);
                let drop = (p.y - floor).max(0.);
                site = grid(p + drift(p) * drop.min(1.));
                let time = delay(p) + (drop / 2.).sqrt();
                // Air between leaves is squeezed out on impact. Thin edge
                // samples carry less material than the dense interior.
                let volume = 0.27 * (0.28 + 0.72 * (q as f32 / 55.).min(1.));
                self.impacts.push(Impact { site: site.xz(), time, volume });
                self.end = self.end.max(time + 0.65);
            }
        }
        self.impacts.sort_unstable_by(|a,b| b.time.total_cmp(&a.time)
            .then(b.site.to_array().cmp(&a.site.to_array())).then(b.volume.total_cmp(&a.volume)));
    }

    fn tile(&mut self, terrain: &Terrain, site: IVec2) -> Option<usize> {
        if let Some(&index) = self.index.get(&site) { return Some(index); }
        if self.blocked.contains(&site) { return None; }
        let g = IVec3::new(site.x, 0, site.y);
        let (_, floor) = soil(terrain, g)?;
        let index = self.tiles.len();
        let p = site.as_vec2();
        let slope = 0.66 + 0.17 * (p.x * 0.55 + p.y * 0.8).sin() + 0.13 * (p.y * 1.15 - p.x * 0.74).cos();
        self.tiles.push(Tile { site, floor: floor/VOXEL, depth: 0., drawn: 0., slope });
        self.index.insert(site, index);
        Some(index)
    }

    fn land(&mut self, terrain: &Terrain, impact: Impact) {
        // Route around a living stem or the player.
        if let Some(i) = self.tile(terrain, impact.site) {
            self.tiles[i].depth += impact.volume;
            return;
        }
        for r in 1..=12 {
            let mut best = None;
            for d in AROUND {
                if let Some(i) = self.tile(terrain, impact.site + r*d) {
                    let height = self.tiles[i].floor + self.tiles[i].depth;
                    if best.is_none_or(|(_, h)| height < h) { best = Some((i, height)); }
                }
            }
            if let Some((i, _)) = best {
                self.tiles[i].depth += impact.volume;
                return;
            }
        }
    }

    fn spread(&mut self, terrain: &Terrain) {
        for i in 0..self.tiles.len() {
            if self.tiles[i].depth < 0.01 { continue; }
            for d in AROUND {
                let Some(j) = self.tile(terrain, self.tiles[i].site + d) else { continue };
                let high = &self.tiles[i];
                let low = &self.tiles[j];
                let slope = high.slope * if d.length_squared() == 1 { 1. } else { std::f32::consts::SQRT_2 };
                let excess = high.floor + high.depth - low.floor - low.depth - slope;
                if excess <= 0. { continue; }
                let flow = (excess * 0.26).min(high.depth);
                self.tiles[i].depth -= flow;
                self.tiles[j].depth += flow;
            }
        }
    }

    // Fixed steps make skipping the sleep animation yield the same bed.
    // Only the final step of a rendered frame needs to dirty terrain.
    fn advance(&mut self, terrain: &mut Terrain, bed: &mut Bed, dt: f32) -> bool {
        self.time += dt;
        let settled = self.time >= self.end;
        let ticks = (self.time.min(self.end) / STEP).ceil() as u32;
        if self.tick == ticks && !settled { return false; }
        while self.tick < ticks {
            self.tick += 1;
            while self.impacts.last().is_some_and(|i| i.time <= self.tick as f32 * STEP) {
                let impact = self.impacts.pop().unwrap();
                self.land(terrain, impact);
            }
            for _ in 0..3 { self.spread(terrain); }
        }
        for tile in &mut self.tiles {
            if (tile.drawn - tile.depth).abs() > 0.012 || (settled && (tile.depth > 0. || tile.drawn > 0.)) {
                bed.cover(terrain, tile.site, tile.depth, settled);
                tile.drawn = tile.depth;
            }
        }
        settled
    }

    pub fn finish(&mut self, terrain: &mut Terrain, bed: &mut Bed, retired: &mut Vec<Entity>) {
        if !self.falling() { return; }
        if self.time < self.end { self.advance(terrain, bed, self.end); }
        retired.extend(self.masses.iter().filter_map(|m| m.surface.entity));
        *self = Self::default();
    }
}

pub(in crate::jungle) fn slump(
    mut commands: Commands, mut stand: ResMut<super::Stand>, mut terrain: ResMut<Terrain>,
    time: Res<Time>, visit: Res<Visit>, replay: Option<Res<Replay>>,
    palette: Res<Palette>, material: Res<TerrainMaterial>, mut meshes: ResMut<Assets<Mesh>>,
) {
    let stand = &mut *stand;
    if !stand.litter.falling() { return; }
    let fast = replay.is_some_and(|r| !r.recording && r.nights > 0);
    let dt = if visit.sleep.is_some_and(|s| s < 0.95) { 0. } else { time.delta_secs() };
    if fast || stand.litter.advance(&mut terrain, &mut stand.bed, dt) {
        stand.litter.finish(&mut terrain, &mut stand.bed, &mut stand.retired);
        stand.changed = true;
    } else {
        for piece in &mut stand.litter.masses {
            piece.draw(stand.litter.time, &mut commands, &mut meshes, &palette, &material);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle::growth::world;
    use facet::{Brush, MeshSettings, Shape, generate::Flat};
    use std::sync::Arc;

    const CENTER: IVec3 = IVec3::new(16, 0, 16);

    fn flat() -> Terrain {
        let mut terrain = Terrain::new(Arc::new(Flat { height: 0.08 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        for y in -1..=0 { terrain.load_now(IVec3::Y * y, &Palette::default()); }
        terrain
    }

    fn canopy(terrain: &Terrain) -> Litter {
        let mut cells = Tissue::new();
        for x in -2..=2 {
            for z in -2..=2 {
                for y in 0..=6 { cells.insert(IVec3::new(x,y,z), (75,mat::LITTER)); }
            }
        }
        let tip = IVec3::Y * 6;
        cells.insert(IVec3::NEG_Y,(50,mat::PLANT_LEAF));
        cells.insert(IVec3::NEG_Y * 2,(55,mat::PLANT_BARK));
        let mut surface = Surface { pose: Transform::from_translation(world(CENTER) + Vec3::Y * 2.), ..default() };
        surface.bent.insert(tip, Vec3::new(0.45, -0.1, 0.15));
        let before = surface.point(tip);
        let mut falling = Litter::default();
        falling.shed(&mut cells, &mut surface);
        assert_eq!(cells.len(), 2);
        assert_eq!(falling.masses.len(), 1);
        assert_eq!(falling.masses[0].surface.point(tip), before);
        falling.release(terrain, &[], Vec3::splat(10.));
        assert_eq!(falling.impacts.len(), 175);
        falling
    }

    #[test]
    fn the_whole_mass_spreads_and_skipping_animation_produces_the_same_bed() {
        let mut terrain = flat();
        let mut bed = Bed::default();
        let mut flow = canopy(&terrain);
        let volume = flow.impacts.iter().map(|i| i.volume).sum::<f32>();
        assert!(!flow.advance(&mut terrain, &mut bed, 0.4));
        assert!(flow.tiles.is_empty());
        while !flow.advance(&mut terrain, &mut bed, 0.032) {}
        assert!((flow.tiles.iter().map(|t| t.depth).sum::<f32>() - volume).abs() < 0.001);
        assert!(flow.tiles.iter().filter(|t| t.depth > 0.05).count() > 25);
        assert!(soil(&terrain, CENTER).unwrap().1 > 0.35);
        let mut fast = flat();
        let mut fast_bed = Bed::default();
        canopy(&fast).finish(&mut fast, &mut fast_bed, &mut vec![]);
        for tile in &flow.tiles {
            for y in 0..=5 {
                let g = IVec3::new(tile.site.x,y,tile.site.y);
                assert_eq!(terrain.sample(g), fast.sample(g), "{g}");
            }
        }
    }

    #[test]
    fn decay_leaves_humus_and_never_rebuilds_a_dug_hole() {
        let mut terrain = flat();
        let mut bed = Bed::default();
        canopy(&terrain).finish(&mut terrain, &mut bed, &mut vec![]);
        let height = soil(&terrain, CENTER).unwrap().1;
        let pit = CENTER + IVec3::X*2;
        assert!(terrain.sculpt(Shape::Sphere { center: world(pit), radius: 0.29 }, Brush::Remove));
        for _ in 0..8 { bed.night(&mut terrain, Vec3::splat(10.)); }
        let (top, final_height) = soil(&terrain, CENTER).unwrap();
        assert!(final_height < height && final_height > 0.08);
        assert_eq!(terrain.sample(top).unwrap().1, mat::HUMUS);
        assert!(terrain.sample(pit).unwrap().0 <= 0);
    }

    #[test]
    fn litter_over_deadwood_survives_its_transfer_and_decay() {
        let mut terrain = flat();
        let mut bed = Bed::default();
        bed.cover(&mut terrain, CENTER.xz(), 4., true);
        assert!(soil(&terrain, CENTER).unwrap().1 > 1.);
        assert!(bed.support(&terrain, CENTER).unwrap() < 0.1);
        let wood = (1..=4).map(|n| (CENTER + IVec3::Y*n, (65,mat::WOOD))).collect();
        bed.bury(&mut terrain, wood);
        assert_eq!(terrain.sample(CENTER+IVec3::Y).unwrap().1, mat::WOOD);
        for _ in 0..4 { bed.night(&mut terrain, Vec3::splat(10.)); }
        assert!(terrain.sample(CENTER+IVec3::Y*4).unwrap().0 < 0);
        assert_eq!(terrain.sample(CENTER+IVec3::Y*3).unwrap().1, mat::WOOD);
        for _ in 0..8 { bed.night(&mut terrain, Vec3::splat(10.)); }
        let (base, height) = soil(&terrain, CENTER).unwrap();
        assert_eq!(terrain.sample(base).unwrap().1, mat::HUMUS);
        // The original four samples of litter retain their humus even
        // when the wood passes through this column.
        assert!((height - (0.08 + 4.*0.18*VOXEL)).abs() < 0.01);
        for i in 1..=4 { assert_ne!(terrain.sample(CENTER+IVec3::Y*i).unwrap().1, mat::WOOD); }
    }

    #[test]
    fn buried_branches_stay_carvable_in_both_deposition_orders() {
        for wood_first in [false,true] {
            let mut terrain = flat();
            let mut bed = Bed::default();
            let g = CENTER + IVec3::Y;
            let wood = Tissue::from([(g,(75,mat::WOOD))]);
            if wood_first { bed.bury(&mut terrain, wood.clone()); }
            bed.cover(&mut terrain, CENTER.xz(), 3., true);
            if !wood_first { bed.bury(&mut terrain, wood); }
            assert_eq!(terrain.sample(g),Some((75,mat::WOOD)));
            assert!(terrain.sample(g+IVec3::Y).is_some_and(|(q,m)| q>0 && mat::is_ground(m)));
            assert!(terrain.sculpt(Shape::Sphere { center: world(g), radius: 0.4 }, Brush::Remove));
            for _ in 0..10 { bed.night(&mut terrain, Vec3::splat(10.)); }
            assert!(terrain.sample(g).unwrap().0 <= 0);
            assert!(terrain.sample(CENTER).unwrap().0 <= 0);
        }
    }

    #[test]
    fn a_fallen_branch_does_not_divert_the_litter_slide() {
        let mut t = flat();
        let mut bed = Bed::default();
        let mut branch = Specimen::pioneer(CENTER);
        branch.life = Life::Dead(0);
        branch.cells.insert(CENTER+IVec3::Y, (75,mat::PLANT_BARK));
        let mut flow = Litter::default();
        let mut leaves = Tissue::from([(CENTER + IVec3::Y*4,(60,mat::LITTER))]);
        flow.shed(&mut leaves, &mut Surface::default());
        flow.release(&t, &[branch], Vec3::splat(10.));
        assert!(flow.tile(&t, CENTER.xz()).is_some());
        bed.bury(&mut t, Tissue::from([(CENTER+IVec3::Y,(75,mat::WOOD))]));
        let mut flow = canopy(&t);
        flow.finish(&mut t, &mut bed, &mut vec![]);
        assert!(t.sample(CENTER+IVec3::Y*2).unwrap().0 > 0);
        assert_eq!(t.sample(CENTER+IVec3::Y).unwrap().1, mat::WOOD);
    }
}
