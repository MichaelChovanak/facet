//! A fracture separates local fields without changing their sampling grid.
//! Extract load-bearing limbs from this plant's voxel graph. Each has a
//! mass, collision probes and a spring at its attachment. Solve impulses at
//! the hinges and the ground at 120 Hz, then retain the resting poses.
mod foliage;
use super::{balance::{Break, woody}, grid, world, Stand, Tissue, NEIGHBORS, VOXEL};
use foliage::Foliage;
use super::super::{Replay, Visit};
use super::field::{Owned, Piece, Surface};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use facet::{mat, Palette, Terrain, terrain::TerrainMaterial};
use std::collections::{HashMap, HashSet, VecDeque};

const STEP: f32 = 1. / 120.;

fn near_ground(terrain: &Terrain, point: Vec3) -> bool {
    if let Some((h,_)) = terrain.generated_ground(point.x, point.z) { return point.y <= h + 2.25; }
    point.y < (super::bed::CEILING as f32 + 1.) * VOXEL
        || (point.y < 7.75 && crate::jungle::outcrop::contains(grid(point)))
}
fn floor(terrain: &Terrain, point: Vec3) -> f32 {
    let mut sample = grid(point).with_y(1);
    if terrain.generated_ground(point.x,point.z).is_some() || crate::jungle::outcrop::contains(sample) {
        return super::soil(terrain, sample).map_or(-8., |(_, y)| y + 0.5 * VOXEL);
    }
    while sample.y < super::bed::CEILING && terrain.sample(sample).is_some_and(|(q,m)| q > 0 && mat::is_ground(m)) {
        sample.y += 1;
    }
    while sample.y >= -32 && !terrain.sample(sample).is_some_and(|(q, m)| q > 0 && mat::is_ground(m)) {
        sample.y -= 1;
    }
    world(sample).y + VOXEL
}
fn key(p: &IVec3) -> (i32, i32, i32) { (p.y, p.x, p.z) }

// Trace the thickest adjoining trunk sample in each layer. Components
// outside its collar give us actual branch bases, including on curved trees.
// Fronds always remain flexible. Never weld touching leaves into a limb.
fn partition(cells: Tissue, pivot: Vec3, species: usize) -> Vec<(Vec3, Tissue)> {
    let mut layers = std::collections::BTreeMap::<i32, Vec<IVec3>>::new();
    for &g in cells.keys() { layers.entry(g.y).or_default().push(g); }
    let mut spine = HashSet::new();
    let mut prev = grid(pivot);
    for layer in layers.values() {
        let best = layer.iter().filter(|g| woody(species, cells[g].1)).min_by_key(|g| {
            let distance = g.xz().distance_squared(prev.xz());
            (distance - cells[g].0 as i32 / 7, key(g))
        });
        if let Some(&p) = best { prev = p; }
        for &g in layer {
            if g.xz().distance_squared(prev.xz()) <= 10 { spine.insert(g); }
        }
    }
    let mut labels = HashMap::new();
    let mut parts = vec![(pivot, Tissue::new())];
    let mut remaining: HashSet<_> = cells.iter().filter_map(|(&g, &(_, m))| {
        (!spine.contains(&g) && woody(species, m)).then_some(g)
    }).collect();
    let mut bases = remaining.iter().copied().filter(|g| NEIGHBORS.iter().any(|d| spine.contains(&(*g + *d)))).collect::<Vec<_>>();
    bases.sort_by_key(key);
    for base in bases {
        if !remaining.remove(&base) { continue; }
        let mut members = vec![base];
        let mut i = 0;
        while i < members.len() {
            let p = members[i];
            for d in NEIGHBORS {
                if remaining.remove(&(p + d)) { members.push(p + d); }
            }
            i += 1;
        }
        if members.len() < 5 || !members.iter().any(|p| p.distance_squared(base) >= 6) { continue; }
        let id = parts.len();
        for g in members { labels.insert(g, id); }
        parts.push((world(base), Tissue::new()));
    }
    // Multi-source flood from the wood. Every sample belongs to exactly
    // one piece, even where a single tree's leaf clusters touch.
    for &g in &spine { labels.insert(g, 0); }
    let mut seeds = labels.keys().copied().collect::<Vec<_>>();
    seeds.sort_by_key(key);
    let mut queue = VecDeque::from(seeds);
    while let Some(g) = queue.pop_front() {
        let id = labels[&g];
        for d in NEIGHBORS {
            let n = g + d;
            if cells.contains_key(&n) && !labels.contains_key(&n) {
                labels.insert(n, id);
                queue.push_back(n);
            }
        }
    }
    for (g, cell) in cells {
        parts[labels.get(&g).copied().unwrap_or(0)].1.insert(g, cell);
    }
    parts.retain(|(_, p)| !p.is_empty());
    parts
}

struct Part {
    cells: Tissue,
    surface: Surface,
    center: Vec3,
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    spin: Vec3,
    inv_mass: f32,
    inv_inertia: f32,
    probes: Vec<Vec3>,
    foliage: Foliage,
    joint: Vec3,
    attached: bool,
    strain: f32,
    impact: f32,
}

enum Release<'a> {
    Hinge(Break),
    Loose(&'a Surface),
}

impl Part {
    fn new(joint: Vec3, cells: Tissue, release: Release<'_>, species: usize, stiffness: f32) -> Self {
        let mut mass = 0;
        let mut moment = IVec3::ZERO;
        for (&g, &(_, m)) in &cells {
            let weight = if woody(species, m) { 16 } else { 1 };
            mass += weight;
            moment += g * weight;
        }
        let center = world(moment) / mass as f32;
        let inertia = cells.iter().map(|(&g, &(_, m))| {
            let weight = if woody(species, m) { 16. } else { 1. };
            weight * world(g).distance_squared(center) as f64
        }).sum::<f64>() as f32;
        let mut foliage = Foliage::new(&cells, species, center, stiffness);
        let (position, rotation, spin, velocity, attached) = match release {
            Release::Hinge(hinge) => {
                let spin = Vec3::Y.cross(hinge.direction) * 0.31;
                (center, Quat::IDENTITY, spin, spin.cross(center - hinge.pivot), true)
            }
            Release::Loose(source) => {
                // Preserve a posed branch's local grid, even when a new cut
                // is made through the bent tip of a grounded frond.
                let pos = source.pose.transform_point(center - source.center);
                foliage.inherit_bend(&source.bent);
                // Tip a vertical stalk towards its overhang. A sideways
                // blade already has room to fall broadside.
                let arm = pos - joint;
                let dir = arm.with_y(0.).try_normalize()
                    .unwrap_or_else(|| super::radial(pos.x * 1.73 + pos.z * 2.17));
                let tip = arm.y.max(0.) / arm.length().max(VOXEL);
                let spin = Vec3::Y.cross(dir) * (0.6 + tip * 1.8);
                (pos, source.pose.rotation, spin, dir * (0.38 + tip * 0.62), false)
            }
        };
        let mut support = cells.iter().filter_map(|(&g, &(_, m))| woody(species, m).then_some(g)).collect::<Vec<_>>();
        if support.is_empty() {
            // A loose leaf has no wood. Give its inner blade real contacts
            // while the outer margin is still allowed to bend on landing.
            let distance = |g: IVec3| world(g).distance_squared(center);
            let nearest = cells.keys().map(|&g| distance(g)).fold(f32::INFINITY, f32::min);
            let core = nearest + 0.32 * inertia / mass as f32;
            support.extend(cells.keys().copied().filter(|&g| distance(g) <= core));
        }
        let mut probes = Vec::new();
        // Extreme samples along a sphere of directions cover the contact
        // hull without putting thousands of leaves through the solver.
        for i in 0..64 {
            let y = 1. - (i as f32 + 0.5) / 32.;
            let d = super::radial(i as f32 * 2.399_963_1) * (1. - y*y).sqrt() + Vec3::Y * y;
            let g = *support.iter().max_by(|a, b| world(**a).dot(d).total_cmp(&world(**b).dot(d)).then(key(a).cmp(&key(b)))).unwrap();
            let r = world(g) - center;
            if !probes.contains(&r) { probes.push(r); }
        }
        Self {
            cells, surface: Surface { center, ..default() }, center, position, rotation,
            velocity, spin, inv_mass: 1. / mass as f32,
            inv_inertia: 1. / (0.67 * inertia).max(0.05 * mass as f32),
            probes, foliage, joint, attached, strain: 0., impact: 0.,
        }
    }

    fn offset(&self, point: Vec3) -> Vec3 { self.rotation * (point - self.center) }
    fn speed_at(&self, r: Vec3) -> Vec3 { self.velocity + self.spin.cross(r) }
    fn inverse(&self, r: Vec3, axis: Vec3) -> f32 {
        self.inv_mass + r.cross(axis).length_squared() * self.inv_inertia
    }
    fn impulse(&mut self, r: Vec3, force: Vec3) {
        self.velocity += force * self.inv_mass;
        self.spin += r.cross(force) * self.inv_inertia;
    }

    fn pin(&mut self, mut parent: Option<&mut Part>) {
        let r = self.offset(self.joint);
        let s = parent.as_ref().map_or(Vec3::ZERO, |p| p.offset(self.joint));
        let target = parent.as_ref().map_or(self.joint, |p| p.position + s);
        let drift = (self.position + r - target) * (0.17 / STEP);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let relative = self.speed_at(r) - parent.as_ref().map_or(Vec3::ZERO, |p| p.speed_at(s));
            let inv = self.inverse(r, axis) + parent.as_ref().map_or(0., |p| p.inverse(s, axis));
            let j = -axis * (relative + drift).dot(axis) / inv;
            self.impulse(r, j);
            if let Some(p) = parent.as_mut() { p.impulse(s, -j); }
        }
    }

    fn ground(&mut self, terrain: &Terrain) {
        for i in 0..self.probes.len() {
            let r = self.rotation * self.probes[i];
            let point = self.position + r;
            if !near_ground(terrain,point) { continue; }
            let depth = floor(terrain, point) - point.y;
            if depth <= 0. { continue; }
            let j = (0.13 * depth / STEP - self.speed_at(r).y) / self.inverse(r, Vec3::Y);
            if j <= 0. { continue; }
            self.impulse(r, Vec3::Y * j);
            let slide = self.speed_at(r).with_y(0.);
            if let Some(dir) = slide.try_normalize() {
                let friction = (slide.length() / self.inverse(r, dir)).min(j * 0.69);
                self.impulse(r, -friction * dir);
            }
            self.impact += j * self.inv_mass;
        }
    }
    fn draw(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, palette: &Palette, material: &TerrainMaterial) {
        if self.surface.entity.is_none() {
            let mesh = self.surface.mesh(&self.cells, palette);
            if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
                self.foliage.bind(&self.cells, self.center, v);
            }
            self.foliage.mesh = meshes.add(mesh);
            self.surface.entity = Some(commands.spawn((
                Owned, Mesh3d(self.foliage.mesh.clone()), MeshMaterial3d(material.0.clone())
            )).id());
        }
        self.foliage.update_mesh(meshes, self.rotation);
        self.surface.pose = Transform::from_translation(self.position).with_rotation(self.rotation);
        commands.entity(self.surface.entity.unwrap()).insert(self.surface.pose);
    }

    fn freeze(mut self) -> Piece {
        self.surface.pose = Transform::from_translation(self.position).with_rotation(self.rotation);
        self.surface.bent = self.foliage.frozen();
        self.surface.trim(&self.cells);
        Piece { cells: self.cells, surface: self.surface }
    }
}

pub(in crate::jungle) struct Falling {
    owner: usize,
    parts: Vec<Part>,
    time: f32,
    remainder: f32,
    // Only a living trunk can pass reserves to a potential cutting.
    cutting: Option<(f32, f32)>,
}

fn leaf_stiffness() -> f32 {
    crate::args::arg::<f32>("--leaf-stiffness").filter(|k| k.is_finite()).unwrap_or(1.).clamp(0.1, 5.)
}

impl Falling {
    pub(super) fn clippings(owner: usize, hit: Vec3, pieces: Vec<Tissue>, species: usize, source: &Surface) -> Self {
        let stiffness = leaf_stiffness();
        let parts = pieces.into_iter().map(|cells| {
            let mut part = Part::new(hit, cells, Release::Loose(source), species, stiffness);
            part.surface.air = source.air.clone();
            part
        }).collect();
        Self { owner, parts, time: 0., remainder: 0., cutting: None }
    }

    pub(super) fn new(owner: usize, hinge: Break, cells: Tissue, parent: &mut super::Specimen) -> Self {
        let species = parent.species;
        // Energy already earned belongs to the plant even before nightfall.
        let available = (parent.reserve + parent.income).min(2.6);
        let reserve = available * 0.46;
        parent.reserve = available - reserve;
        parent.income = 0.;
        let hydration = parent.hydration;
        let stiffness = leaf_stiffness();
        let parts = partition(cells, hinge.pivot, species).into_iter()
            .map(|(joint, cells)| {
                let mut part = Part::new(joint, cells, Release::Hinge(hinge), species, stiffness);
                part.surface.air = parent.surface.air.clone();
                part
            }).collect();
        parent.surface.trim(&parent.cells);
        Self { owner, parts, time: 0., remainder: 0., cutting: Some((reserve, hydration)) }
    }

    fn resting(&self) -> bool {
        let delay = if self.cutting.is_none() { 0.45 } else { 2. };
        self.time > 5.5 || (self.time > delay && self.parts.iter()
            .all(|p| p.velocity.length_squared() + p.spin.length_squared() < 0.008))
    }

    // A broken branch no longer draws on the trunk. Split the finite
    // reserve by mass, keeping connected joints on a single water budget.
    fn settle(self, stand: &mut Stand) {
        let species = stand.plants[self.owner].species;
        stand.changed = true;
        let Some((reserve, hydration)) = self.cutting else {
            stand.clippings(species, self.parts.into_iter().map(Part::freeze).collect());
            return;
        };
        let total: f32 = self.parts.iter().map(|p| p.inv_mass.recip()).sum();
        let mut trunk = vec![];
        let mut remaining = reserve;
        for (index, part) in self.parts.into_iter().enumerate() {
            if index == 0 || part.attached {
                trunk.push(part.freeze());
            } else {
                let share = reserve * part.inv_mass.recip() / total;
                remaining -= share;
                stand.cutting(species, vec![part.freeze()], share, hydration);
            }
        }
        stand.cutting(species, trunk, remaining, hydration);
    }

    fn step(&mut self, terrain: &Terrain) {
        self.time += STEP;
        for p in &mut self.parts {
            p.velocity.y -= 9.81 * STEP;
            p.impact = 0.;
            p.bend(terrain);
            p.spin *= 0.997;
            if self.cutting.is_none() {
                // Lightweight clippings shed speed in the air and settle
                // quickly once their core comes to rest.
                p.velocity *= 1. - STEP * (0.65 + 0.14 * p.velocity.length()).min(4.);
                if p.foliage.active { p.spin *= 0.97; }
            }
            if self.time > 3.2 {
                // Brush and soil dissipate the slide after the first impact.
                p.velocity.x *= 0.976;
                p.velocity.z *= 0.976;
                p.spin *= 0.978;
            }
        }
        let (trunk, limbs) = self.parts.split_first_mut().unwrap();
        if (trunk.rotation * Vec3::Y).y < 0.24 || self.time > 3.1 { trunk.attached = false; }
        for limb in limbs.iter_mut().filter(|l| l.attached) {
            let bend = (trunk.rotation * limb.rotation.inverse()).to_scaled_axis();
            let damping = (trunk.spin - limb.spin) * 12.;
            let torque = (bend * 92. + damping) * STEP / (limb.inv_inertia + trunk.inv_inertia);
            limb.spin += torque * limb.inv_inertia;
            trunk.spin -= torque * trunk.inv_inertia;
        }
        for _ in 0..7 {
            if trunk.attached { trunk.pin(None); }
            for limb in limbs.iter_mut().filter(|p| p.attached) { limb.pin(Some(trunk)); }
            trunk.ground(terrain);
            for limb in limbs.iter_mut() { limb.ground(terrain); }
        }
        for limb in limbs.iter_mut().filter(|l| l.attached) {
            let bend = trunk.rotation.angle_between(limb.rotation);
            // A hard landing weakens the joint. A branch held against
            // the soil can also fail under its parent's continued weight.
            limb.strain += limb.impact * 0.11 + (bend - 0.18).max(0.) * STEP * 4.;
            if bend > 0.21 && bend + limb.strain > 0.67 {
                limb.attached = false;
            }
        }
        for p in &mut self.parts {
            p.position += p.velocity * STEP;
            p.rotation = (Quat::from_scaled_axis(p.spin * STEP) * p.rotation).normalize();
        }
    }
}

pub(in crate::jungle) fn animate(
    mut commands: Commands, mut stand: ResMut<Stand>, time: Res<Time>, visit: Res<Visit>,
    replay: Option<Res<Replay>>, palette: Res<Palette>, material: Res<TerrainMaterial>,
    mut terrain: ResMut<Terrain>, mut meshes: ResMut<Assets<Mesh>>, owned: Query<Entity, With<Owned>>,
) {
    if std::mem::take(&mut stand.fresh) {
        for id in &owned { commands.entity(id).despawn(); }
        terrain.object_colliders.clear();
    }
    // Finish the very same fixed steps under the sleep fade or before
    // replay advances the clock. No branch is discarded at a day boundary.
    let fast = visit.sleep.is_some_and(|s| s >= 0.29) || replay.is_some_and(|r| r.nights > 0 && !r.recording);
    for mut body in std::mem::take(&mut stand.pending) {
        body.remainder += time.delta_secs();
        while (fast || body.remainder >= STEP) && !body.resting() {
            body.remainder -= STEP;
            body.step(&terrain);
        }
        let rest = body.resting();
        for part in &mut body.parts {
            part.draw(&mut commands, &mut meshes, &palette, &material);
            if rest {
                part.surface.register(&mut terrain, meshes.get(&part.foliage.mesh).unwrap());
            }
        }
        if rest { body.settle(&mut stand); } else { stand.pending.push(body); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle::{Jungle, Stand, plantings, viewpoint, Visit};
    use facet::MeshSettings;
    use std::sync::{Arc, atomic::AtomicBool};

    fn clipping_plot() -> (Stand, Terrain) {
        let mut terrain = Terrain::new(Arc::new(facet::generate::Flat { height: 0.08 }),
            MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for x in -1..=0 {
            for z in -1..=0 {
                for y in -1..=0 { terrain.load_now(IVec3::new(x,y,z), &palette); }
            }
        }
        (Stand::plant(&[], Some(&[])), terrain)
    }

    #[test]
    fn clipping_a_leaf_keeps_the_tree_and_drops_both_leaf_and_cuttings() {
        use super::super::{Life, Specimen};
        let (mut stand, mut terrain) = clipping_plot();
        let mut tree = Specimen::pioneer(IVec3::ZERO);
        tree.seed = false;
        tree.species = 29;
        tree.reserve = 1.8;
        for y in 0..=14 { tree.cells.insert(IVec3::Y*y, (64,mat::PLANT_BARK)); }
        for x in 1..=12 { tree.cells.insert(IVec3::new(x, 11, 0), (47,mat::PLANT_LEAF)); }
        let before = tree.cells.len();
        stand.plants.push(tree);
        let id = World::new().spawn_empty().id();
        stand.register_for_test(0, id, &mut terrain, &Palette::default());
        stand.carve(&mut terrain, Some(id), Vec3::new(1., 2.75, 0.));
        assert_eq!(stand.plants[0].reserve, 1.8);
        assert_eq!(stand.plants[0].highest(), 14);
        assert!(stand.plants[0].cells.contains_key(&IVec3::new(2,11,0)));
        let mut cut = stand.pending.pop().expect("a cut leaf should fall");
        assert_eq!(cut.parts.len(),2);
        assert_eq!(cut.parts.iter().map(|p| p.cells.len()).sum::<usize>() + stand.plants[0].cells.len(),before);
        assert!(cut.parts.iter().all(|p| !p.attached));
        for _ in 0..40 { cut.step(&terrain); }
        assert!(cut.parts.iter().all(|p| p.position.y < 2.55 && p.position.y > 1.));
        while !cut.resting() { cut.step(&terrain); }
        cut.settle(&mut stand);
        let landed = &stand.plants[1];
        assert!(matches!(landed.life, Life::Clipped));
        for piece in &landed.pieces {
            for &g in piece.cells.keys() {
                let y = piece.surface.point(g).y;
                assert!((0.04..0.6).contains(&y), "suspended clipping at {y}");
            }
        }
        let eye = Vec3::splat(6.);
        let mut visit = Visit::new(4);
        visit.dawn(&mut stand, &mut terrain, eye);
        assert!(stand.plants[1].pieces.iter().flat_map(|p| p.cells.values()).all(|v| v.1 == mat::LITTER));
        visit.dawn(&mut stand, &mut terrain, eye);
        assert!(stand.litter.falling());
        stand.finish_litter(&mut terrain);
        assert_eq!(stand.plants.len(),1);
        assert!(matches!(stand.plants[0].life, Life::Rooted));
        let deposits = || (-8..20).flat_map(|x| (-8..8).map(move |z| IVec3::new(x,0,z)));
        assert!(deposits().any(|g| stand.bed.covered(g.xz())));
        for _ in 0..18 { visit.dawn(&mut stand, &mut terrain, eye); }
        assert!(!deposits().any(|g| stand.bed.covered(g.xz())));
        assert!(deposits().any(|g| terrain.sample(g).unwrap().1 == mat::HUMUS));
    }

    #[test]
    fn a_leaf_released_from_a_rotated_limb_keeps_its_world_pose() {
        let (mut stand, mut terrain) = clipping_plot();
        let id = World::new().spawn_empty().id();
        let tip = IVec3::Y*12;
        let mut cells = Tissue::new();
        for y in 0..=12 {
            cells.insert(IVec3::Y*y, (55, if y <= 4 { mat::PLANT_BARK } else { mat::PLANT_LEAF }));
        }
        let mut surface = Surface {
            entity: Some(id), center: Vec3::Y,
            pose: Transform::from_xyz(0., 1.75, 0.).with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)),
            ..default()
        };
        surface.bent.insert(tip, Vec3::new(0.,0.12,-0.21));
        let original = surface.point(tip);
        let hit = surface.point(IVec3::Y*7);
        stand.cutting(32, vec![Piece { cells, surface }], 1., 1.);
        stand.carve(&mut terrain, Some(id), hit);
        assert!(!stand.plants[0].pieces[0].cells.contains_key(&tip));
        let cut = stand.pending.pop().unwrap();
        let leaf = cut.parts.into_iter().find(|p| p.cells.contains_key(&tip)).unwrap().freeze();
        assert!(original.distance(leaf.surface.point(tip)) < 0.0001);
    }

    #[test]
    #[ignore = "uses the authored Coral star density field"]
    fn the_trailhead_flower_composts_its_bloom_and_can_reflower_twice() {
        use crate::jungle::STAR;
        let (mut stand, mut terrain) = clipping_plot();
        let mut flower = crate::jungle::catalog(5)[4].clone();
        flower.species = 5;
        stand.plants.push(super::super::Specimen::new(&flower));
        let id = World::new().spawn_empty().id();
        stand.register_for_test(0, id, &mut terrain, &Palette::default());
        let eye = viewpoint(10).translation - STAR;
        let dir = (Vec3::new(0.13,1.25,0.) - eye).normalize();
        let (owner, hit) = Stand::pick(&terrain, eye, dir, 5.5).unwrap();
        assert_eq!(owner,Some(id));
        let before = stand.plants[0].cells.len();
        let petals = |plant: &super::super::Specimen| plant.cells.values().filter(|v| mat::is_bloom(v.1)).count();
        let full = petals(&stand.plants[0]);
        stand.carve(&mut terrain, owner, hit);
        let mut cut = stand.pending.pop().expect("a severed stalk should fall");
        assert!(stand.plants[0].cells.values().all(|v| !mat::is_bloom(v.1)));
        assert_eq!(cut.parts.iter().map(|p| p.cells.len()).sum::<usize>() + stand.plants[0].cells.len(), before);
        while !cut.resting() { cut.step(&terrain); }
        cut.settle(&mut stand);
        let bloom = stand.plants[1].pieces.iter().max_by_key(|p| p.cells.len()).unwrap();
        assert!(bloom.surface.pose.translation.y < 1.3);
        assert!(bloom.cells.values().any(|v| mat::is_bloom(v.1)));
        let mut visit = Visit::new(10);
        for _ in 0..2 { visit.dawn(&mut stand, &mut terrain, eye); }
        stand.finish_litter(&mut terrain);
        assert_eq!(stand.plants.len(),1);
        assert!((-16..16).any(|x| (-16..16).any(|z| stand.bed.covered(IVec2::new(x,z)))));
        let mut opening = false;
        for _ in 0..18 {
            visit.dawn(&mut stand, &mut terrain, eye);
            let plant = &stand.plants[0];
            let n = petals(plant);
            opening |= n > 0 && n < full;
            if n == full { break; }
        }
        assert!(opening && petals(&stand.plants[0]) == full);
        assert_eq!(stand.plants.len(), 1);
        assert!(!stand.plants[0].seed);
        stand.register_for_test(0, id, &mut terrain, &Palette::default());
        stand.carve(&mut terrain, owner, hit);
        assert_eq!(petals(&stand.plants[0]), 0);
        let mut cut = stand.pending.pop().unwrap();
        while !cut.resting() { cut.step(&terrain); }
        cut.settle(&mut stand);
        for _ in 0..20 {
            visit.dawn(&mut stand, &mut terrain, eye);
            if petals(&stand.plants[0]) == full { break; }
        }
        assert_eq!(petals(&stand.plants[0]), full);
    }

    #[test]
    #[ignore = "uses the generated field-botany catalogue or Node.js"]
    fn all_blue_spire_fields_are_rooted_and_release_their_crown_when_felled() {
        let mut terrain = Terrain::new(Arc::new(facet::generate::Flat { height: 0.08 }),
            MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for x in -1..=0 {
            for z in -1..=0 {
                for y in -1..=0 { terrain.load_now(IVec3::new(x,y,z), &palette); }
            }
        }
        for (i, template) in crate::jungle::spires().iter().enumerate() {
            let mut plant = template.clone();
            plant.species = crate::jungle::SPIRE;
            let mut stand = Stand::new(&[plant]);
            let tree = &mut stand.plants[0];
            let mut loose = Tissue::new();
            tree.prune(&terrain, &mut loose);
            assert!(loose.is_empty(), "spire {i} contains unsupported tissue");
            let before = tree.cells.len();
            stand.fell(&mut terrain, 0, Vec3::new(0., 1.8, 4.));
            let stump = &stand.plants[0];
            assert!(!stump.cells.is_empty() && stump.highest() == 4);
            let crown = stand.pending.pop().expect("crown should detach");
            let detached = crown.parts.iter().map(|p| p.cells.len()).sum::<usize>();
            assert!(detached > before / 2 && detached + stump.cells.len() == before, "spire {i}");
        }
    }

    #[test]
    #[ignore = "uses the generated field-botany catalogue or Node.js"]
    fn palms_settle_on_the_wood() {
        let mut terrain = Terrain::new(Arc::new(facet::generate::Flat { height: 0.08 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for x in -2..=2 {
            for z in -2..=2 {
                for y in -1..=0 {
                    terrain.load_now(IVec3::new(x,y,z), &palette);
                }
            }
        }
        let catalog = crate::jungle::catalog(32);
        for (species, side) in [(25, 1.), (32, 1.), (27, 1.), (25, -1.), (32, -1.), (27, -1.)] {
            let mut plant = catalog[species-1].clone();
            plant.species = species;
            let mut stand = Stand::new(&[plant]);
            stand.fell(&mut terrain, 0, Vec3::new(side, 1.85, 4.5 * side));
            let mut tree = stand.pending.pop().unwrap();
            for _ in 0..660 { tree.step(&terrain); }
            let trunk = &tree.parts[0];
            let mut heights=trunk.cells.iter().filter(|(_,v)| woody(species, v.1))
                .map(|(&g,_)| (trunk.position + trunk.offset(world(g))).y).collect::<Vec<_>>();
            heights.sort_by(f32::total_cmp);
            let median = heights[heights.len()/2];
            let tilt = (trunk.rotation * Vec3::Y).y;
            println!("species {species}, side {side}, wood height min {:.2} median {median:.2} max {:.2}, axis.y {tilt:.2}",
                heights[0], heights.last().unwrap());
            assert!(heights[0] < 0.45 && median < 1.1, "palm propped up by its fronds");
            assert!(tilt.abs() < 0.28, "trunk not horizontal");
            assert!(trunk.velocity.length() < 0.45);
        }
    }

    #[test]
    #[ignore = "uses the generated field-botany catalogue or Node.js"]
    fn trailhead_tree_breaks_and_regrows() {
        let beds = Arc::new(plantings());
        let jungle = Jungle { island: None, beds: beds.clone(), calm: Arc::new(AtomicBool::new(true)) };
        let mut terrain = Terrain::new(Arc::new(jungle), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for y in -1..=1 {
            for z in 0..=3 {
                for x in -2..=1 {
                    terrain.load_now(IVec3::new(x,y,z), &palette);
                }
            }
        }
        let mut stand = Stand::new(&beds[1]);
        let mut visit = Visit::new(4);
        let mut view = viewpoint(4);
        for _ in 0..45 { visit.walk(&mut view, &default(), &terrain, 1./60., None); }
        assert!(visit.body.grounded);
        let i = stand.target(&view).unwrap();
        let other = stand.plants[i+1].cells.clone();
        visit.advance(&mut stand, &terrain, 60.);
        assert!(stand.plants[i].income > 0.);
        stand.fell(&mut terrain, i, view.translation);
        assert_eq!(stand.plants[i].shoots.len(), 2);
        assert_eq!(stand.plants[i+1].cells, other);
        let mut tree = stand.pending.pop().unwrap();
        println!("trunk + limbs {:?}", tree.parts.iter().map(|l| l.cells.len()).collect::<Vec<_>>());
        let mut max_bend: f32 = 0.;
        for step in 0..660 {
            tree.step(&terrain);
            let trunk = &tree.parts[0];
            for p in &tree.parts[1..] {
                if p.attached { max_bend = max_bend.max(p.rotation.angle_between(trunk.rotation)); }
                assert!(p.position.is_finite() && p.position.distance(p.center) < 30.);
            }
            if step%60==59 {
                println!("t={:.1} trunk {:.2?}, max bend {max_bend:.2}, broken {} max speed {:.2}",
                    (step+1) as f32 * STEP,trunk.position,tree.parts[1..].iter().filter(|p| !p.attached).count(),
                    tree.parts.iter().map(|p|p.velocity.length()).fold(0.,f32::max));
            }
        }
        assert!(max_bend>0.10);
        assert!(tree.parts[1..].iter().any(|p| !p.attached));
        // The surviving crown can prop up the far end. Check that the cut
        // end is on the ground, the trunk tips past 60° and motion settles.
        let trunk = &tree.parts[0];
        let cut_end = trunk.position + trunk.offset(trunk.joint);
        assert!((-0.1..1.).contains(&cut_end.y));
        assert!((trunk.rotation * Vec3::Y).y < 0.5);
        assert!(trunk.velocity.length() < 0.5);
        tree.settle(&mut stand);
        assert!(stand.plants.iter().any(|p| !p.pieces.is_empty()));
        let stump = stand.plants[i].cells.len();
        for _ in 0..6 { visit.dawn(&mut stand, &mut terrain, view.translation); }
        assert_eq!(visit.day, 7);
        assert!(stand.plants[i].cells.len()>stump);
        assert!(stand.plants[i].shoots.len()>2);
        assert!(stand.plants.iter().any(|p| p.seed && p.cells.values().any(|v| mat::is_bloom(v.1))));

        // Follow two small plants under the actual fallen crown. Lookup
        // by site because a dead plant eventually loses its field and ID.
        let patches = [IVec2::new(-45,64), IVec2::new(-37,80)];
        stand.finish_litter(&mut terrain);
        stand.daylight(&terrain, 0.);
        for site in patches {
            let p = stand.plants.iter().find(|p| p.root.xz() == site).unwrap();
            assert!(!p.seed && p.light == 0. && p.buried > 0.9);
        }
        visit.dawn(&mut stand, &mut terrain, view.translation);
        assert!(visit.message.contains("smothered"));
        for _ in 0..13 { visit.dawn(&mut stand, &mut terrain, view.translation); }
        for site in patches {
            // A wind-dispersed seed can claim the gap before the dormant
            // pioneer germinates at the precise center of the old plant.
            assert!(stand.plants.iter().any(|p| p.root.xz().distance_squared(site) < 16
                && p.species == super::super::flower::CORAL_STAR && p.light > 0.
                && !p.cells.is_empty() && matches!(p.life,super::super::Life::Rooted)));
        }

        // Exercise the normal click path with the same tree, rather than
        // the whole-trunk shortcut. Aim through the low trunk from spawn.
        crate::jungle::restore(&mut terrain, false);
        let mut stand = Stand::new(&beds[1]);
        let mut clicks = 0;
        for dx in [0., -0.35, -0.56, -0.35, 0., 0.36, 0.55, 0.36] {
            let wood = Vec3::new(-1.3 + dx, 1.35, 16.);
            let id = Entity::from_bits(1);
            stand.register_for_test(i, id, &mut terrain, &palette);
            let Some((owner, hit)) = Stand::pick(&terrain, view.translation, wood - view.translation, 5.5) else { continue };
            clicks += 1;
            if stand.carve(&mut terrain, owner, hit).is_some() { break; }
            println!("bite {} at {:?}, support {}", clicks,hit,stand.plants[i].support);
        }
        assert!(!stand.pending.is_empty());
        println!("Trailhead notch caused a fall after {clicks} clicks");
        assert!(stand.plants[i].cut);
    }

    #[test]
    #[ignore = "uses the generated field-botany catalogue or Node.js"]
    fn the_same_palm_can_die_or_root() {
        let beds = Arc::new(plantings());
        let jungle = Jungle { island: None, beds: beds.clone(), calm: Arc::new(AtomicBool::new(true)) };
        let mut terrain = Terrain::new(Arc::new(jungle), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for y in -1..=1 {
            for z in 0..=3 {
                for x in -1..=2 { terrain.load_now(IVec3::new(x,y,z), &palette); }
            }
        }
        let eye = viewpoint(7).translation;
        // Same wood and landing. Extra daylight before the cut pays for
        // quicker rooting. A more vigorous individual can also root early.
        for (seed, daylight, survives) in [(7, 0., false), (7, 100., true), (3, 0., true)] {
            crate::jungle::restore(&mut terrain, false);
            let mut stand = Stand::new(&beds[1]);
            stand.seed = seed;
            let mut visit = Visit::new(7);
            let view = viewpoint(6);
            let i = stand.target(&view).unwrap();
            visit.advance(&mut stand, &terrain, daylight);
            stand.fell(&mut terrain, i, view.translation);
            let mut tree = stand.pending.pop().unwrap();
            while !tree.resting() { tree.step(&terrain); }
            tree.settle(&mut stand);
            for _ in 0..8 { visit.dawn(&mut stand, &mut terrain, eye); }
            let alive = stand.plants.iter().any(|p| !p.pieces.is_empty() && p.highest() > 6);
            assert_eq!(alive, survives, "seed {seed} after {daylight} seconds");
        }
    }

    #[test]
    fn fracture_preserves_the_original_crossing_and_rest_keeps_the_bend() {
        use super::super::{Plant, Specimen};
        let mut bytes = [(-20_i8) as u8, 0].repeat(27);
        bytes[26..28].copy_from_slice(&[60, mat::PLANT_LEAF]);
        let plant = Plant {
            species: 32, root: IVec3::ZERO, min: -IVec3::ONE,
            size: IVec3::splat(3), samples: bytes.into(),
        };
        let mut rooted = Specimen::new(&plant);
        let hinge = Break { layer: 0, pivot: Vec3::ZERO, direction: Vec3::X };
        let cells = std::mem::take(&mut rooted.cells);
        let mut body = Falling::new(0, hinge, cells, &mut rooted);
        let mut part = body.parts.pop().unwrap();
        let palette = Palette::default();
        let mesh = part.surface.mesh(&part.cells, &palette);
        let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
        assert_eq!(positions.len(), 24);
        for &p in positions {
            // q +60 to -20 crosses at 3/4 of a cell, even on a chunk corner.
            assert!((Vec3::from(p).length() - 0.75 * VOXEL).abs() < 1e-6);
        }
        part.foliage.bind(&part.cells, part.center, positions);
        let mut meshes = Assets::<Mesh>::default();
        part.foliage.mesh = meshes.add(mesh);
        let mut ground = Terrain::new(Arc::new(facet::generate::Flat { height: 0.1 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        ground.load_now(IVec3::ZERO, &palette);
        part.rotation = Quat::from_rotation_x(1.3);
        part.bend(&ground);
        part.foliage.update_mesh(&mut meshes, part.rotation);
        let handle = part.foliage.mesh.clone();
        let frozen = part.freeze();
        let rebuilt = frozen.surface.mesh(&frozen.cells, &palette);
        let vertices = |mesh: &Mesh| {
            let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
            let mut points = v.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>();
            points.sort();
            points
        };
        assert!(frozen.surface.bent[&IVec3::ZERO].y > 0.1);
        assert_eq!(vertices(meshes.get(&handle).unwrap()), vertices(&rebuilt));
    }

    #[test]
    #[ignore = "uses the generated field-botany catalogue or Node.js"]
    fn jade_deadwood_reaches_the_ground_after_losing_its_canopy() {
        let beds = Arc::new(plantings());
        let jungle = Jungle { island: None, beds: beds.clone(), calm: Arc::new(AtomicBool::new(true)) };
        let mut terrain = Terrain::new(Arc::new(jungle), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let palette = Palette::default();
        for y in -1..=1 {
            for z in 0..=3 {
                for x in -3..=1 { terrain.load_now(IVec3::new(x,y,z), &palette); }
            }
        }
        let mut stand = Stand::new(&beds[1]);
        let mut visit = Visit::new(9);
        let view = viewpoint(4);
        let i = stand.target(&view).unwrap();
        stand.fell(&mut terrain, i, view.translation);
        let mut tree = stand.pending.pop().unwrap();
        while !tree.resting() { tree.step(&terrain); }
        tree.settle(&mut stand);
        for _ in 0..6 { visit.dawn(&mut stand, &mut terrain, viewpoint(9).translation); }
        let mut wood = HashSet::new();
        for y in 0..=40 {
            for z in 20..110 {
                for x in -90..=0 {
                    let g = IVec3::new(x,y,z);
                    if terrain.sample(g).is_some_and(|(q,m)| m == mat::WOOD && q > 0) { wood.insert(g); }
                }
            }
        }
        assert!(wood.len() > 500);
        while let Some(&start) = wood.iter().next() {
            let mut stack = vec![start];
            let mut part = vec![];
            let mut support = vec![];
            while let Some(g) = stack.pop() {
                if !wood.remove(&g) { continue; }
                part.push(g);
                let on_ground = terrain.sample(g - IVec3::Y)
                    .is_some_and(|(q,m)| q > 0 && mat::is_ground(m));
                if on_ground { support.push(world(g).xz()); }
                for d in NEIGHBORS { stack.push(g+d); }
            }
            if part.len() < 10 { continue; }
            let mean = world(part.iter().copied().sum()) / part.len() as f32;
            assert!(!support.is_empty(), "floating wood near {mean:?}");
            let pivot = super::super::wood::pivot(&mut support, mean.xz());
            assert!(pivot.distance(mean.xz()) <= VOXEL, "unbalanced wood near {mean:?}");
        }
    }
}
