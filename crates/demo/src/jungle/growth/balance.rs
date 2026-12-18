//! Test the load above a damaged horizontal section of one trunk. Distances
//! here are in cells. This is a game bending rule, not an engineering model.
use super::{Specimen, Tissue, VOXEL, world};
use bevy::prelude::*;
use facet::mat;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct Break {
    pub layer: i32,
    pub pivot: Vec3,
    pub direction: Vec3,
}

pub(super) fn woody(species: usize, m: u8) -> bool {
    (mat::PLANT_BARK..mat::GRASS_TINT).contains(&m) || (species == 27 && m == 24)
}

// The original section is retained across successive bites. Compare the
// load against the surviving wood, never the silhouette of a neighboring tree.
pub(super) fn damage(tree: &mut Specimen, cut: &HashSet<IVec3>, hit: Vec3) -> Option<Break> {
    let mut layers = Vec::new();
    for g in cut {
        if (2..=15).contains(&(g.y - tree.root.y)) && tree.cells.get(g).is_some_and(|&(_, m)| woody(tree.species, m)) {
            layers.push(g.y);
        }
    }
    if layers.is_empty() { return None; }
    layers.sort_unstable();
    layers.dedup();
    let mut weak = None;
    for y in layers {
        let section = tree.cells.iter().filter(|(g, (_, m))| g.y == y && woody(tree.species, *m));
        let mut left = Vec::new();
        let mut count = 0;
        let mut before = IVec3::ZERO;
        for (&g, _) in section {
            count += 1;
            before += g;
            if !cut.contains(&g) { left.push(g); }
        }
        let healthy = *tree.sections.entry(y).or_insert(count);
        let fraction = left.len() as f32 / healthy as f32;
        if weak.as_ref().is_none_or(|(best, ..): &(f32, _, _, _)| fraction < *best) {
            weak = Some((fraction, y, left, before.as_vec3() / count as f32));
        }
    }
    let (fraction, layer, left, previous) = weak?;
    tree.support = tree.support.min(fraction);
    if fraction > 0.80 { return None; } // Bark chips alone do not fell a leaning tree.
    let center = if left.is_empty() { previous }
        else { left.iter().copied().sum::<IVec3>().as_vec3() / left.len() as f32 };
    let (mass, gravity) = load(tree.species, &tree.cells, layer, cut)?;
    let offset = (gravity - center).with_y(0.);
    let bias = (hit / VOXEL - center).with_y(0.).normalize_or_zero();
    let direction = (offset + bias * 0.35).try_normalize().unwrap_or(Vec3::X);
    let reach = left.iter().map(|g| (g.as_vec3() - center).dot(direction)).fold(0., f32::max) + 0.5;
    // Compressive stress rises as wood is lost. Leverage increases the
    // bending stress as the mass moves toward the edge of the support.
    let lever = offset.length() / reach;
    let stress = mass * (1. + 1.7 * lever) / (left.len().max(1) as f32 * 1100.);
    if !left.is_empty() && lever < 1. && stress < 1. { return None; }
    Some(Break { layer, pivot: (center + direction * (reach - 0.5)) * VOXEL, direction })
}

fn load(species: usize, cells: &Tissue, layer: i32, cut: &HashSet<IVec3>) -> Option<(f32, Vec3)> {
    // Integer moments keep the result independent of map iteration order.
    let mut mass = 0;
    let mut weighted = IVec3::ZERO;
    for (&g, &(_, m)) in cells {
        if g.y <= layer || cut.contains(&g) { continue; }
        let weight = if woody(species, m) { 16 } else { 1 };
        mass += weight;
        weighted += g * weight;
    }
    (mass > 0).then(|| (mass as f32 / 16., weighted.as_vec3() / mass as f32))
}

pub(super) fn chop(tree: &Specimen, eye: Vec3) -> Break {
    let mut sum = IVec3::ZERO;
    let mut count = 0;
    for &g in tree.cells.keys().filter(|g| g.y == tree.root.y+4) {
        sum += g;
        count += 1;
    }
    let pivot = if count > 0 { world(sum) / count as f32 } else { world(tree.root + IVec3::Y*4) };
    let away = (pivot - eye).with_y(0.).try_normalize().unwrap_or(Vec3::NEG_Z);
    // The axe action makes a side notch slightly away from the player.
    // Freehand bites instead follow the mass of the unsupported crown.
    let direction = (away * 0.20 + Vec3::Y.cross(away)).normalize();
    Break { layer: tree.root.y+5, pivot, direction }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column() -> Specimen {
        let mut p = Specimen::pioneer(IVec3::ZERO);
        p.seed = false;
        p.species = 29;
        for y in 0..25 {
            for x in -2..=2 {
                for z in -2..=2 { p.cells.insert(IVec3::new(x,y,z), (60,mat::PLANT_BARK)); }
            }
        }
        p
    }

    #[test]
    fn a_small_notch_holds_but_a_one_sided_cut_tips_before_severance() {
        let mut tree = column();
        let shallow = (0..3).map(|i| IVec3::new(2,5,i-1)).collect();
        assert!(damage(&mut tree, &shallow, Vec3::X).is_none());
        for g in shallow { tree.cells.remove(&g); }
        let deep = tree.cells.keys().copied().filter(|g| g.y == 5 && g.x >= 0).collect();
        let hinge = damage(&mut tree, &deep, Vec3::X).unwrap();
        assert_eq!(hinge.layer,5);
        assert!(hinge.direction.x > 0.99);
        assert!((tree.support - 0.4).abs() < 0.001);
    }

    #[test]
    fn the_same_notch_fails_under_a_heavier_crown() {
        let mut tree = column();
        let cut = tree.cells.keys().copied().filter(|g| g.y == 5 && g.x >= 1).collect();
        assert!(damage(&mut tree, &cut, Vec3::X).is_none());
        for x in -9..=9 {
            for y in 25..=49 {
                for z in -9..=9 { tree.cells.insert(IVec3::new(x,y,z), (45,mat::PLANT_BARK)); }
            }
        }
        assert!(damage(&mut tree, &cut, Vec3::X).is_some());
    }
}
