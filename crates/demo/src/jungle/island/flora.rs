//! Establish the forest on a coarse lattice before building any meshes.
//! Parent trees scatter their species into nearby sites. Light, available
//! soil water, grade and spacing filter the seedlings at each round.
use super::super::SPIRE;
use super::{Island, VOXEL, hash, noise};
use bevy::prelude::*;
use facet::mat;

struct Patch {
    root: IVec3,
    moisture: f32,
    grade: f32,
    clearance: f32,
    light: f32,
}

impl Island {
    fn habitat(&self, p: Vec2) -> Option<Patch> {
        let xz = (p / VOXEL).round().as_ivec2();
        let site = self.at(xz);
        let grade = self.slope(xz);
        if site.h < 0.6 || site.h > 15. || site.mat == mat::STONE || grade > 0.65 || site.clearance < 0.45 {
            return None;
        }
        let root = IVec3::new(xz.x, (site.h / VOXEL).floor() as i32, xz.y);
        // Inward-draining sites and humus favor a wetter understory. This
        // is an establishment estimate. Dawn uses the actual water stores.
        let neighbors = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
        let runon = neighbors.iter().filter(|&&d| self.at(xz + d * 6).h > site.h + 0.15).count();
        let base = match site.mat {
            mat::HUMUS => 0.71,
            mat::SOIL => 0.54,
            mat::SAND => 0.22,
            _ => 0.34,
        };
        let moisture =
            (base + runon as f32 * 0.09 - 0.40 * grade + 0.18 * noise(self.seed ^ 416, p, 10.)).clamp(0., 1.);
        Some(Patch { root, moisture, grade, clearance: site.clearance, light: 1. })
    }

    pub(super) fn establish(&self) -> (Vec<(usize, IVec3)>, Vec<IVec3>) {
        let random = |stream: u32, i: i32| hash(self.seed ^ stream, i, 73);
        let mut trees = Vec::<(usize, IVec3)>::new();
        let mut result = vec![];
        let mut seedlings: Vec<IVec3> = vec![];
        let pos = |root: IVec3| root.xz().as_vec2() * VOXEL;
        let scatter = |stream: u32, i: i32| Vec2::new(random(stream, i), random(stream + 1, i)) * 116. - 58.;
        let near = |stream: u32, i: i32| Vec2::from_angle(random(stream, i) * std::f32::consts::TAU);

        // Initial seed rain, followed by three generations of local dispersal.
        // The surviving adults can reuse a recipe without sharing any damage.
        for round in 0..4 {
            let parents = trees.len();
            for i in 0..if round == 0 { 370 } else { 280 } {
                let s = 1120 + round * 19;
                let parent = if round == 0 || parents == 0 || random(s, i) < 0.2 {
                    None
                } else {
                    Some(trees[(random(s + 1, i) * parents as f32) as usize])
                };
                let p = parent.map_or_else(
                    || scatter(s + 2, i),
                    |(_, root)| pos(root) + near(s + 4, i) * (5.5 + 8. * random(s + 5, i)),
                );
                let Some(site) = self.habitat(p) else { continue };
                if (p.y > 10. && p.y < 46. && p.x.abs() < 6.6)
                    || site.clearance < 2.2
                    || site.grade > 0.47
                    || site.root.y < 5
                {
                    continue;
                }
                let distance =
                    trees.iter().map(|&(_, root)| pos(root).distance_squared(p)).fold(f32::INFINITY, f32::min);
                let gap = 5.6 + 2.3 * (1. - site.moisture);
                if distance < gap * gap {
                    continue;
                }
                let roll = random(s + 6, i);
                let species = if site.root.y < 10 {
                    if roll < 0.74 { 32 } else { 25 }
                } else if let Some((sp, _)) = parent
                    && (sp >= 29 || site.moisture < 0.5)
                {
                    sp
                } else if site.moisture > 0.66 {
                    if roll < 0.56 { 29 } else { 31 }
                } else if roll < 0.6 {
                    SPIRE
                } else {
                    27
                };
                // A Blue spire used to win both the dry-site lottery and
                // almost every descendant site. Let a nearby adult leave
                // room for lower crowns without thinning the whole forest.
                let species = if species == SPIRE
                    && trees
                        .iter()
                        .any(|&(sp, g)| sp == SPIRE && pos(g).distance_squared(pos(site.root)) < 12. * 12.)
                    && random(s + 7, i) < 0.84
                {
                    if site.moisture > 0.62 {
                        29
                    } else if random(s + 8, i) < 0.48 {
                        27
                    } else if site.root.y < 16 {
                        25
                    } else {
                        26
                    }
                } else {
                    species
                };
                trees.push((species, site.root));
                if trees.len() >= 105 {
                    break;
                }
            }
            if trees.len() >= 105 {
                break;
            }
        }
        result.extend_from_slice(&trees);

        // Patches of related low plants, split by sun and water niches.
        // Reserve some open sites for actual seed-to-bloom growth in play.
        let crowded = |at: IVec3, others: &[(usize, IVec3)], seeds: &[IVec3], gap: f32| {
            let p = pos(at);
            others.iter().any(|&(_, r)| pos(r).distance_squared(p) < gap * gap)
                || seeds.iter().any(|&r| pos(r).distance_squared(p) < 1.)
        };
        for i in 0..1100 {
            let p = scatter(510, i);
            let Some(mut site) = self.habitat(p) else { continue };
            let nearest =
                trees.iter().map(|&(_, root)| pos(root).distance_squared(p)).fold(200., f32::min).sqrt();
            site.light = (nearest / 5.).clamp(0., 1.);
            if nearest < 1.2 || site.moisture < 0.2 || site.grade > 0.52 {
                continue;
            }
            if site.light > 0.72 && site.moisture > 0.48 && random(77, i) < 0.17 && seedlings.len() < 24 {
                if !crowded(site.root, &result, &seedlings, 1.) {
                    seedlings.push(site.root);
                }
                continue;
            }
            let roll = random(723, i);
            let species = if site.clearance < 1.4 || (p.y > 10. && p.x.abs() < 4.3) {
                if roll > 0.75 { 14 } else { 13 }
            } else if site.moisture > 0.67 && site.light < 0.85 {
                if roll < 0.54 { 12 } else { 10 }
            } else if site.light > 0.64 && roll < 0.24 {
                5
            } else if site.light < 0.6 {
                11
            } else if roll < 0.58 {
                3
            } else {
                9
            };
            let spacing = if matches!(species, 13 | 14) { 1. } else { 2.3 };
            if crowded(site.root, &result, &seedlings, spacing) {
                continue;
            }
            result.push((species, site.root));
            for j in 0..3 {
                let offset = p + near(845 + j, i) * (0.95 + 0.9 * random(895 + j, i));
                let Some(small) = self.habitat(offset) else { continue };
                if small.grade > 0.57 || crowded(small.root, &result, &seedlings, 0.84) {
                    continue;
                }
                result.push((if j == 0 && roll < 0.35 { 15 } else { 13 }, small.root));
            }
            if result.len() >= 480 {
                break;
            }
        }
        (result, seedlings)
    }
}
