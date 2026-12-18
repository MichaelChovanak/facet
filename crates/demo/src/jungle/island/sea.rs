//! Shallow turquoise water over the island shelf, fading to open sea.
//! This is a visual sea surface. The sand and rock beneath are terrain.
use super::{Island, VOXEL, noise};
use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, mesh::PrimitiveTopology, prelude::*};

pub(in crate::jungle) fn ocean(
    island: &Island,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let mut points = vec![];
    let mut colors = vec![];
    // A fine shelf near land and a low-detail apron to the horizon.
    for (radius, step, hole) in [(64, 1, 0), (384, 8, 64), (1536, 64, 384)] {
        for z in (-radius..radius).step_by(step as usize) {
            for x in (-radius..radius).step_by(step as usize) {
                if (-hole..hole).contains(&x) && (-hole..hole).contains(&z) {
                    continue;
                }
                let p = Vec2::new(x as f32, z as f32);
                let s = step as f32;
                let corners = [Vec2::ZERO, Vec2::Y, Vec2::ONE, Vec2::X].map(|c| p + s * c);
                for tri in [[0, 1, 2], [0, 2, 3]] {
                    let mid = (corners[tri[0]] + corners[tri[1]] + corners[tri[2]]) / 3.;
                    let depth = -island.at((mid / VOXEL).round().as_ivec2()).h;

                    let shelf = 1. - super::smooth(56., 64., mid.abs().max_element());
                    let shoal = shelf * ((0.8 - depth * 0.21) * (1. + noise(9, mid, 11.) * 0.18)).clamp(0., 1.);
                    let ripple = shelf * noise(814, mid, 1.6) * 0.024;
                    let mut color = Vec3::new(0.075, 0.32, 0.415).lerp(Vec3::new(0.28, 0.79, 0.70), shoal);
                    color += Vec3::splat(ripple);
                    if depth.abs() < 0.29 && noise(145, mid, 2.) > -0.22 {
                        color = color.lerp(Vec3::new(0.85, 0.98, 0.85), 0.62);
                    }
                    let rgb = Color::srgb(color.x, color.y, color.z).to_linear();
                    for i in tri {
                        points.push([corners[i].x, 0., corners[i].y]);
                        colors.push([rgb.red, rgb.green, rgb.blue, 1.]);
                    }
                }
            }
        }
    }
    let normals = vec![[0., 1., 0.]; points.len()];
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial { unlit: true, ..default() })),
        Transform::IDENTITY,
        NotShadowCaster,
    ));
}
