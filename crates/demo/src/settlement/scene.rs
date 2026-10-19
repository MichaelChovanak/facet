//! Ashgrove's places, built from the engine's low-poly primitives on the
//! flat world (no new art): six homes, the granary (and its burnt
//! aftermath), market stalls, the meeting stones, the workshop, the
//! traders' camp, fields and the woodlot. Positions come from the
//! scenario's logical locations; nothing here collides (routes stay open).

use bevy::prelude::*;
use facet::human::HumanAssets;
use facet::lowpoly::MeshBuilder;
use facet::settlement::plugin::Settlement;
use facet::settlement::world::LocationKind;

/// The flat world's ground height.
pub const GROUND: f32 = 2.2;

#[derive(Component)]
pub struct GranaryIntact;
#[derive(Component)]
pub struct GranaryBurnt;
#[derive(Component)]
pub struct Embers {
    pub phase: f32,
}

fn c(r: f32, g: f32, b: f32) -> Color {
    Color::srgb(r, g, b)
}

const WALL: (f32, f32, f32) = (0.78, 0.70, 0.55);
const TIMBER: (f32, f32, f32) = (0.45, 0.32, 0.20);
const THATCH: (f32, f32, f32) = (0.72, 0.60, 0.30);
const STONE: (f32, f32, f32) = (0.55, 0.55, 0.56);
const CLOTH_A: (f32, f32, f32) = (0.70, 0.25, 0.22);
const CLOTH_B: (f32, f32, f32) = (0.25, 0.45, 0.65);
const CHAR: (f32, f32, f32) = (0.12, 0.10, 0.09);
const ASH: (f32, f32, f32) = (0.32, 0.30, 0.28);

fn t(rgb: (f32, f32, f32)) -> Color {
    c(rgb.0, rgb.1, rgb.2)
}

/// A gabled house: walls, a ridge roof, a door.
fn house(b: &mut MeshBuilder, w: f32, h: f32, d: f32, wall: Color, roof: Color) {
    b.cuboid(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w * 0.5, h * 0.5, d * 0.5), wall);
    // A gabled roof: the gable triangle swept along x, overhanging a little.
    let gable = |x: f32| [Vec3::new(x, h, -d * 0.62), Vec3::new(x, h + d * 0.55, 0.0), Vec3::new(x, h, d * 0.62)];
    b.band(&gable(-w * 0.56), &gable(w * 0.56), roof);
    b.cuboid(Vec3::new(0.0, 0.9, d * 0.5 + 0.02), Vec3::new(0.45, 0.9, 0.05), t(TIMBER));
}

fn granary(burnt: bool) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    if burnt {
        // Charred stumps of the frame, a collapsed roof, ash heaps.
        for (x, z) in [(-2.6, -2.2), (2.6, -2.2), (-2.6, 2.2), (2.6, 2.2), (0.0, -2.2)] {
            b.prism(Vec3::new(x, 0.0, z), Vec3::new(x * 0.95, 1.6 + (x + z).abs() * 0.2, z), 0.22, 0.14, 5, 1.0, t(CHAR));
        }
        b.cuboid(Vec3::new(0.0, 0.25, 0.0), Vec3::new(2.8, 0.25, 2.4), t(ASH));
        b.blob(Vec3::new(-1.0, 0.5, 0.6), Vec3::new(1.1, 0.5, 0.9), 0.15, 7, t(CHAR), |_| true);
        b.blob(Vec3::new(1.2, 0.45, -0.7), Vec3::new(0.9, 0.45, 0.8), 0.15, 9, t(ASH), |_| true);
        b.prism(Vec3::new(-3.0, 0.6, 0.0), Vec3::new(3.0, 1.4, 0.4), 0.18, 0.18, 4, 1.0, t(CHAR));
    } else {
        // A tall timber barn on a stone footing.
        b.cuboid(Vec3::new(0.0, 0.35, 0.0), Vec3::new(3.2, 0.35, 2.8), t(STONE));
        house(&mut b, 6.0, 5.0, 5.0, t(TIMBER), t(THATCH));
        b.cuboid(Vec3::new(0.0, 3.4, 2.53), Vec3::new(0.6, 0.6, 0.05), t(CHAR));
    }
    b
}

fn stalls() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for (i, (x, z)) in [(-4.0, -2.0), (0.0, -3.5), (4.0, -1.5), (-2.0, 3.0), (3.0, 3.2)].into_iter().enumerate() {
        let cloth = if i % 2 == 0 { t(CLOTH_A) } else { t(CLOTH_B) };
        for (dx, dz) in [(-1.0, -0.6), (1.0, -0.6), (-1.0, 0.6), (1.0, 0.6)] {
            b.prism(Vec3::new(x + dx, 0.0, z + dz), Vec3::new(x + dx, 2.2, z + dz), 0.07, 0.06, 5, 1.0, t(TIMBER));
        }
        b.cuboid(Vec3::new(x, 0.9, z), Vec3::new(1.05, 0.08, 0.65), t(TIMBER));
        b.cuboid(Vec3::new(x, 2.25, z), Vec3::new(1.2, 0.06, 0.8), cloth);
        b.blob(Vec3::new(x - 0.4, 1.1, z), Vec3::new(0.3, 0.18, 0.25), 0.1, i as u32 + 3, t(THATCH), |_| true);
    }
    b
}

fn stones() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for k in 0..7 {
        let a = k as f32 / 7.0 * std::f32::consts::TAU;
        let (x, z) = (a.cos() * 3.8, a.sin() * 3.8);
        b.prism(Vec3::new(x, 0.0, z), Vec3::new(x, 1.6 + (k % 3) as f32 * 0.35, z), 0.42, 0.3, 5, 0.7, t(STONE));
    }
    b.cuboid(Vec3::new(0.0, 0.15, 0.0), Vec3::new(1.0, 0.15, 1.0), t(STONE));
    b
}

fn workshop() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    house(&mut b, 6.5, 3.0, 4.5, t(WALL), c(0.45, 0.25, 0.20));
    b.prism(Vec3::new(2.3, 2.0, -1.2), Vec3::new(2.3, 5.0, -1.2), 0.4, 0.35, 4, 1.0, t(STONE));
    b.cuboid(Vec3::new(-1.0, 0.45, 3.2), Vec3::new(1.2, 0.45, 0.5), t(TIMBER));
    b
}

fn camp() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for (i, (x, z)) in [(-4.0, 0.0), (3.5, -2.0), (1.0, 4.0)].into_iter().enumerate() {
        b.cuboid(Vec3::new(x, 0.9, z), Vec3::new(1.2, 0.35, 0.8), if i == 0 { t(CLOTH_A) } else { t(TIMBER) });
        for (dx, dz) in [(-0.8, -0.85), (0.8, -0.85), (-0.8, 0.85), (0.8, 0.85)] {
            b.prism(Vec3::new(x + dx, 0.45, z + dz - 0.1), Vec3::new(x + dx, 0.45, z + dz + 0.1), 0.45, 0.45, 7, 1.0, t(CHAR));
        }
    }
    for (x, z) in [(-1.0, -4.0), (5.0, 3.0)] {
        b.prism(Vec3::new(x, 0.0, z), Vec3::new(x, 2.4, z), 1.5, 0.05, 4, 1.0, c(0.30, 0.42, 0.32));
    }
    b
}

fn fields() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for r in -3..=3 {
        b.cuboid(Vec3::new(0.0, 0.12, r as f32 * 2.0), Vec3::new(7.0, 0.12, 0.5), c(0.42, 0.33, 0.20));
        for k in -6..=6 {
            b.prism(Vec3::new(k as f32, 0.2, r as f32 * 2.0), Vec3::new(k as f32, 0.9, r as f32 * 2.0), 0.18, 0.05, 4, 1.0, c(0.75, 0.66, 0.30));
        }
    }
    b
}

fn woodlot() -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for (x, z) in [(-3.0, -2.0), (2.0, -3.0), (-1.0, 2.5), (3.5, 1.5), (0.0, 0.0)] {
        b.prism(Vec3::new(x, 0.0, z), Vec3::new(x, 0.5, z), 0.35, 0.32, 7, 1.0, t(TIMBER));
    }
    for k in 0..4 {
        b.prism(Vec3::new(-2.0, 0.3 + k as f32 * 0.35, 4.5), Vec3::new(2.0, 0.3 + k as f32 * 0.35, 4.5), 0.18, 0.18, 6, 1.0, t(TIMBER));
    }
    b
}

/// Build every place where the scenario put it.
pub fn spawn_scene(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, assets: Res<HumanAssets>, s: Res<Settlement>) {
    let material = assets.material.clone();
    let mut put = |b: MeshBuilder, x: f32, z: f32, yaw: f32, extra: Option<(bool, bool)>| {
        let mut e = commands.spawn((Mesh3d(meshes.add(b.build())), MeshMaterial3d(material.clone()), Transform::from_xyz(x, GROUND, z).with_rotation(Quat::from_rotation_y(yaw))));
        match extra {
            Some((true, _)) => {
                e.insert(GranaryBurnt).insert(Visibility::Hidden);
            }
            Some((false, _)) => {
                e.insert(GranaryIntact);
            }
            None => {}
        }
    };
    for l in s.sim.graph.locations.values() {
        let [x, z] = l.pos;
        // Face the plaza.
        let yaw = (-(x - 0.0)).atan2(-(z + 30.0)) + std::f32::consts::PI;
        match l.kind {
            LocationKind::Home => {
                let mut b = MeshBuilder::new();
                house(&mut b, 4.5, 2.6, 3.6, t(WALL), t(THATCH));
                // Homes sit just behind their doorstep spot.
                let back = Vec2::new(x, z + 30.0).normalize_or_zero() * 4.0;
                put(b, x + back.x, z + back.y, yaw, None);
            }
            LocationKind::Granary => {
                put(granary(false), x - 4.0, z - 5.5, 0.5, Some((false, false)));
                put(granary(true), x - 4.0, z - 5.5, 0.5, Some((true, false)));
            }
            LocationKind::Market => put(stalls(), x, z, 0.2, None),
            LocationKind::Council => put(stones(), x, z, 0.0, None),
            LocationKind::Workshop => put(workshop(), x + 4.5, z - 3.0, -0.3, None),
            LocationKind::Arrival => put(camp(), x, z - 2.0, 0.0, None),
            LocationKind::Fields => put(fields(), x, z, 0.3, None),
            LocationKind::Woodlot => put(woodlot(), x, z, -0.2, None),
            LocationKind::Junction | LocationKind::Away => {}
        }
    }
    // A worn path mark at each waypoint.
    for l in s.sim.graph.locations.values().filter(|l| l.kind == LocationKind::Junction) {
        let mut b = MeshBuilder::new();
        b.cuboid(Vec3::new(0.0, 0.02, 0.0), Vec3::new(1.5, 0.02, 1.5), c(0.52, 0.45, 0.34));
        commands.spawn((Mesh3d(meshes.add(b.build())), MeshMaterial3d(assets.material.clone()), Transform::from_xyz(l.pos[0], GROUND, l.pos[1])));
    }
}

/// The aftermath: the burnt granary replaces the intact one once the fire
/// has happened (also after loading a save), with embers while the hazard
/// lasts.
#[allow(clippy::type_complexity)]
pub fn show_aftermath(
    mut commands: Commands,
    s: Res<Settlement>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<HumanAssets>,
    mut intact: Query<&mut Visibility, (With<GranaryIntact>, Without<GranaryBurnt>)>,
    mut burnt: Query<&mut Visibility, (With<GranaryBurnt>, Without<GranaryIntact>)>,
    mut embers: Query<(Entity, &Embers, &mut Transform)>,
    time: Res<Time>,
) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let burned = s.sim.fire.event.is_some();
    for mut v in &mut intact {
        *v = if burned { Visibility::Hidden } else { Visibility::Inherited };
    }
    for mut v in &mut burnt {
        *v = if burned { Visibility::Inherited } else { Visibility::Hidden };
    }
    let hot = s.sim.hazards.first().cloned();
    match hot {
        Some(h) if embers.is_empty() => {
            let mut b = MeshBuilder::new();
            b.blob(Vec3::ZERO, Vec3::splat(0.12), 0.2, 3, c(1.0, 0.55, 0.15), |_| true);
            let mesh = meshes.add(b.build());
            let glow = assets.material.clone();
            for k in 0..40 {
                let a = k as f32 * 2.4;
                let r = (k % 7) as f32 * 0.6;
                commands.spawn((Embers { phase: k as f32 * 0.37 }, Mesh3d(mesh.clone()), MeshMaterial3d(glow.clone()), Transform::from_xyz(h.center[0] - 4.0 + a.cos() * r, GROUND + 0.5, h.center[1] - 5.5 + a.sin() * r)));
            }
        }
        Some(_) => {
            let t = time.elapsed_secs();
            for (_, e, mut tf) in &mut embers {
                let rise = ((t * 0.4 + e.phase).fract()) * 5.0;
                tf.translation.y = GROUND + 0.4 + rise;
                tf.scale = Vec3::splat(1.0 - rise / 5.5);
            }
        }
        None => {
            for (e, _, _) in &embers {
                commands.entity(e).despawn();
            }
        }
    }
}
