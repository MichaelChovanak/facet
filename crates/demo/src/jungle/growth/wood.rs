//! A canopy can prop up a limb until the leaves dry out. During sleep,
//! release dead joints and roll each bare piece downhill under its own
//! weight. Preserve rigid wood and its cut faces in their original field.
use super::{Piece, Surface, VOXEL, grid, world};
use bevy::prelude::*;
use facet::Terrain;
use std::collections::HashMap;

// Gravity is supported inside the convex hull of actual contacts. Outside,
// the nearest point on that hull is the pivot for the next small rotation.
pub(super) fn pivot(points: &mut Vec<Vec2>, center: Vec2) -> Vec2 {
    points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() == 1 { return points[0]; }
    let mut hull = Vec::<Vec2>::new();
    for _ in 0..2 {
        let start = hull.len();
        for &p in points.iter() {
            while hull.len() >= start + 2 {
                let b = hull[hull.len()-1];
                let a = hull[hull.len()-2];
                if (b-a).perp_dot(p-b) > 0. { break; }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        points.reverse();
    }
    let mut inside = hull.len() >= 3;
    let mut closest = hull[0];
    for i in 0..hull.len() {
        let a = hull[i];
        let edge = hull[(i+1) % hull.len()] - a;
        if edge.perp_dot(center-a) < 0. { inside = false; }
        let p = a + edge * ((center-a).dot(edge) / edge.length_squared()).clamp(0., 1.);
        if p.distance_squared(center) < closest.distance_squared(center) { closest = p; }
    }
    if inside { center } else { closest }
}

// Solve only the final pose under the sleep fade. Each step puts the
// lowest point on the soil, then permits a rotation that lowers the center
// of mass. Ground height is cached per column for this solve.
fn settle(piece: &mut Piece, terrain: &Terrain, bed: &super::bed::Bed, eye: Vec3) {
    let mut sites: Vec<_> = piece.cells.keys().copied().collect();
    sites.sort_unstable_by_key(|g| (g.y, g.z, g.x));
    let mut mass = 0.;
    let mut center = Vec3::ZERO;
    for g in &sites {
        let weight = f32::from(piece.cells[g].0).min(64.);
        mass += weight;
        center += weight * world(*g);
    }
    center /= mass;
    let offsets: Vec<_> = sites.iter().map(|&g| world(g) - center).collect();
    let s = &mut piece.surface;
    let mut com = s.pose.transform_point(center - s.center);
    let mut rotation = s.pose.rotation;
    let mut ground = HashMap::new();
    let mut support = Vec::new();
    let mut height = |r: Quat, contacts: &mut Vec<(Vec2, f32)>| {
        let mut h = f32::NEG_INFINITY;
        contacts.clear();
        for &offset in &offsets {
            let d = r * offset;
            let xz = com.xz() + d.xz();
            let g = grid(Vec3::new(xz.x, 0., xz.y));
            let floor = ground.entry(g.xz()).or_insert_with(|| bed.support(terrain, g));
            let Some(floor) = *floor else { continue };
            let required = floor + 0.55 * VOXEL - d.y;
            h = h.max(required);
            contacts.push((xz, required));
        }
        h
    };
    let mut samples = Vec::new();
    let mut y = height(rotation, &mut samples);
    if !y.is_finite() { return; }
    for _ in 0..64 {
        support.clear();
        support.extend(samples.iter().filter_map(|&(p, h)| (y-h < 0.045).then_some(p)));
        let radial = com.xz() - pivot(&mut support, com.xz());
        let axis = if radial.length() > 0.075 {
            Vec3::new(radial.y, 0., -radial.x).normalize()
        } else if support.len() == 1 && offsets.iter().any(|&d| (rotation * d).y < -0.5) {
            // An exactly upright loose stick is an unstable equilibrium.
            Vec3::Z
        } else { break };
        let mut progress = false;
        for angle in [0.12, 0.06, 0.03, 0.015, 0.0075] {
            let trial = (Quat::from_axis_angle(axis, angle) * rotation).normalize();
            let next = height(trial, &mut samples);
            if next.is_finite() && next < y - 1e-5 {
                rotation = trial;
                y = next;
                progress = true;
                break;
            }
        }
        if !progress { break; }
    }
    com.y = y;
    let pose = Transform::from_translation(com + rotation * (s.center - center)).with_rotation(rotation);
    if offsets.iter().any(|&d| {
        let p = com + rotation * d;
        p.xz().distance(eye.xz()) < 0.57 && (p.y - eye.y).abs() < 2.
    }) { return; }
    s.pose = pose;
    s.dirty = true;
}

// A cut can separate two pieces which were formerly one rigid limb.
// Once the leaf bridges are gone they must find their own supports.
pub(super) fn rebalance(parts: &mut Vec<Piece>, terrain: &Terrain, bed: &super::bed::Bed, eye: Vec3) {
    for mut part in std::mem::take(parts) {
        // One limb can shed its last leaves before the rest of the crown.
        if part.cells.is_empty() || part.cells.values().any(|cell| cell.1 == facet::mat::LITTER) {
            parts.push(part);
            continue;
        }
        for cells in super::components(part.cells) {
            let mut piece = Piece { cells, surface: Surface {
                pose: part.surface.pose, center: part.surface.center, air: part.surface.air.clone(),
                entity: part.surface.entity.take(), dirty: true, ..default()
            }};
            piece.surface.trim(&piece.cells);
            settle(&mut piece, terrain, bed, eye);
            parts.push(piece);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facet::{MeshSettings, Palette, generate::Flat, mat};
    use std::sync::Arc;

    fn flat() -> Terrain {
        let mut terrain = Terrain::new(Arc::new(Flat { height: 0.1 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        terrain.load_now(IVec3::ZERO, &Palette::default());
        terrain
    }

    fn stick() -> Piece {
        let cells = (0..=12).map(|i| (IVec3::X*i, (68,mat::PLANT_BARK))).collect();
        let surface = Surface {
            pose: Transform::from_xyz(1.,0.25,3.).with_rotation(Quat::from_rotation_z(1.08)),
            ..default()
        };
        Piece { cells, surface }
    }

    #[test]
    fn support_is_the_contact_hull_not_its_bounding_box() {
        let mut contacts = vec![Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ZERO];
        let inside = Vec2::splat(0.25);
        assert_eq!(pivot(&mut contacts, inside), inside);
        assert_eq!(pivot(&mut contacts, Vec2::ONE), Vec2::splat(0.5));
    }

    #[test]
    fn a_limb_balancing_on_one_end_tips_rigidly_before_transfer() {
        let mut branch = stick();
        let a = IVec3::ZERO;
        let b = IVec3::X * 12;
        let tip = branch.surface.point(b);
        assert!(tip.y > 2.5);
        settle(&mut branch, &flat(), &default(), Vec3::splat(7.));
        let base = branch.surface.point(a);
        let end = branch.surface.point(b);
        assert!(base.y < 0.32 && end.y < 0.32, "base {base:?}, end {end:?}");
        assert!((end.distance(base) - 3.).abs() < 1e-5);
    }

    #[test]
    fn a_cut_separates_two_independently_supported_pieces() {
        let mut branch = stick();
        branch.cells.remove(&(IVec3::X * 6));
        let mut parts = vec![branch];
        rebalance(&mut parts, &flat(), &default(), Vec3::splat(7.));
        assert_eq!(parts.len(), 2);
        for part in &parts {
            assert_eq!(part.cells.len(), 6);
            assert!(part.cells.keys().all(|&g| part.surface.point(g).y < 0.32));
        }
    }
}
