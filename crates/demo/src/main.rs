//! facet demo: walk a low-poly marching-cubes world and sculpt it.
//!
//! Click: capture mouse   Esc: release   WASD/Space/Shift: move, jump, sprint
//! F: fly   LMB: dig   RMB: build a cube   Wheel: brush size   1-6: material
//! G: paint mode (RMB recolors instead of building)
//! R: block alignment: grid (castle walls, default) / face me
//!
//! Dev flags: --seed N, --flat (flat test world), --voxel SIZE, --interp 0..1, --shot PATH [--yaw R --pitch R] (screenshot once the
//! world has loaded, then quit).

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PresentMode};
use facet::field::MaterialId;
use facet::generate::Hills;
use facet::player::cursor_locked;
use facet::terrain::Stones;
use facet::{Brush, FacetPlugin, RayHit, FirstPerson, FirstPersonCamera, Palette, Shape, Terrain, TerrainSet, mat};

const SEA_LEVEL: f32 = 1.2;
const REACH: f32 = 10.0;

fn arg<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

fn main() {
    let seed = arg("--seed").unwrap_or(7);
    let mut app = App::new();
    if let Some(path) = arg::<String>("--shot") {
        app.insert_resource(AutoShot { path, timer: 0.0, taken: false });
        app.add_systems(Update, auto_shot);
    }
    app
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "facet".into(),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(terrain_plugin(seed))
        .init_resource::<Tool>()
        .add_systems(Startup, (spawn_player, spawn_water, spawn_hud))
        .add_systems(Update, (tool_input, sculpt, follow_water, update_hud).chain().after(TerrainSet))
        .run();
}

/// Voxel size sets the facet scale: bigger voxels = bigger, flatter triangles.
fn terrain_plugin(seed: u32) -> FacetPlugin {
    let mut plugin = if std::env::args().any(|a| a == "--flat") {
        FacetPlugin::new(facet::generate::Flat { height: 2.2 })
    } else {
        FacetPlugin::new(Hills::new(seed))
    };
    plugin.settings.voxel_size = arg("--voxel").unwrap_or(plugin.settings.voxel_size);
    plugin.settings.interpolation = arg("--interp").unwrap_or(plugin.settings.interpolation);
    plugin
}

#[derive(Resource)]
struct Tool {
    material: MaterialId,
    /// Cube edge length; the dig sphere scales with it.
    size: f32,
    paint: bool,
    /// Seconds until the next dig/paint/build may fire.
    cooldown: f32,
    /// How long the build button has been held this press.
    build_held: f32,
    /// Blocks placed so far (each one is a new stone).
    placed: u32,
    align: Align,
}

/// Would this block occupy space an existing block already fills? (Neighbours
/// may share a face and the hair of overlap that fuses them, nothing more.)
fn overlaps_stone(shape: &Shape, stones: &Stones) -> bool {
    let Shape::Box { center, half, .. } = *shape else { return false };
    stones.values().any(|s| match *s {
        Shape::Box { center: c, half: h, .. } => {
            let gap = (c - center).abs() - (h + half);
            gap.max_element() < -0.1 * half.min_element()
        }
        _ => false,
    })
}

/// Height of an existing same-size block directly beside `center` (sharing
/// a side face) within half a block vertically, nearest first.
fn course_height(center: Vec3, size: f32, stones: &Stones) -> Option<f32> {
    let eps = 0.05 * size;
    stones
        .values()
        .filter_map(|s| match *s {
            Shape::Box { center: c, half, rotation } if rotation == Quat::IDENTITY && (half.x * 2.0 - size * 1.02).abs() < eps => Some(c),
            _ => None,
        })
        .filter(|c| {
            let d = (*c - center).abs();
            let beside = ((d.x - size).abs() < eps && d.z < eps) || ((d.z - size).abs() < eps && d.x < eps);
            beside && d.y > 1e-3 && d.y <= size * 0.5 + eps
        })
        .min_by(|a, b| (a.y - center.y).abs().total_cmp(&(b.y - center.y).abs()))
        .map(|c| c.y)
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Align {
    /// Axis-aligned blocks on a half-block lattice: courses line up into
    /// castle walls.
    #[default]
    Grid,
    /// Upright, one flat face turned toward you, placed exactly where aimed.
    FaceMe,
}

/// The cube a build click places against `hit`.
fn place_cube(hit: &RayHit, size: f32, eye: Vec3, align: Align, stones: &Stones) -> Shape {
    let half = size * 0.5;
    match align {
        Align::FaceMe => Shape::cube_facing(hit.point + hit.normal * size * 0.45, size, eye),
        Align::Grid => {
            // Flush against the face we hit, then snapped to a half-block
            // lattice so neighbours share edges and courses share heights.
            // Along the face's axis we snap INTO the surface (never leave a
            // gap under a block on rough ground; it sinks in like a footing).
            // Use the face's dominant axis, not the raw normal: blocks have
            // slightly rounded edges, and a tilted normal there would drop the
            // new block half a step.
            let n = hit.normal;
            let axis = if n.x.abs() > n.y.abs() && n.x.abs() > n.z.abs() { 0 } else if n.y.abs() > n.z.abs() { 1 } else { 2 };
            let mut out = Vec3::ZERO;
            out[axis] = n[axis].signum();
            let target = hit.point + out * half;
            let mut center = Vec3::ZERO;
            for i in 0..3 {
                let v = target[i] / half;
                center[i] = half * if i != axis {
                    v.round()
                } else if n[i] > 0.0 {
                    (v + 0.05).floor()
                } else {
                    (v - 0.05).ceil()
                };
            }
            // Keep courses level: rough ground can tip the snap a half-step up
            // or down, so if a same-size block sits right beside this one at
            // nearly the same height, lay this one at exactly its height.
            if let Some(y) = course_height(center, size, stones) {
                center.y = y;
            }
            // A hair oversized so flush neighbours fuse with no crack between them.
            Shape::Box { center, half: Vec3::splat(half * 1.02), rotation: Quat::IDENTITY }
        }
    }
}

/// Give each stone block one of the cut-stone shades. Off for now: a single
/// even color reads more like dressed castle stone (see also
/// `Palette::stone_jitter` for subtle per-stone variation).
const STONE_SHADES: bool = false;

/// Stone builds as cut-stone blocks with grout joints; brick gets grout too;
/// everything else is a plain union.
fn build_brush(material: MaterialId, n: u32) -> Brush {
    match material {
        mat::STONE => {
            let shade = if STONE_SHADES { (n.wrapping_mul(2_654_435_761) >> 16) as usize % mat::CUT_STONE.len() } else { 0 };
            Brush::Block { material: mat::CUT_STONE[shade] }
        }
        mat::BRICK => Brush::Block { material: mat::BRICK },
        _ => Brush::Add(material),
    }
}

/// Digging and painting repeat continuously while held.
const DIG_INTERVAL: f32 = 0.09;
/// Max build rate: one blob per click, and at most this often.
const BUILD_INTERVAL: f32 = 0.25;
/// Holding build starts repeating (at BUILD_INTERVAL) after this delay.
const BUILD_HOLD_DELAY: f32 = 0.4;
/// Dig/paint sphere radius as a fraction of the tool size: a bit more than
/// half, so digging where a cube stands removes it cleanly.
const DIG_RADIUS: f32 = 0.6;

impl Default for Tool {
    fn default() -> Self {
        Self { material: mat::STONE, size: 1.5, paint: false, cooldown: 0.0, build_held: 0.0, placed: 0, align: Align::Grid }
    }
}

#[derive(Component)]
struct Water;

#[derive(Component)]
struct HudText;

#[derive(Resource)]
struct AutoShot {
    path: String,
    timer: f32,
    taken: bool,
}

/// Wait for the player to land and chunks to finish meshing, then capture.
fn auto_shot(
    mut commands: Commands,
    time: Res<Time>,
    mut shot: ResMut<AutoShot>,
    players: Query<(&FirstPerson, &Transform)>,
    mut terrain: ResMut<Terrain>,
    mut exit: MessageWriter<AppExit>,
    mut stamped: Local<bool>,
) {
    let Some((fp, body)) = players.iter().find(|(p, _)| p.placed) else { return };
    shot.timer += time.delta_secs();
    // --stamp: build a few cubes ahead of the camera to eyeball the brush.
    if !*stamped && shot.timer > 1.0 && std::env::args().any(|a| a == "--stamp") {
        let eye = body.translation + Vec3::Y * fp.tuning.eye_height;
        let fwd = Quat::from_rotation_y(fp.yaw) * Vec3::NEG_Z;
        let mut n = 0;
        // A stone wall (left) and a brick wall (right), 3 courses in running
        // bond, built through the same grid placement a player click uses:
        // each block is dropped onto whatever is below (ground or the course
        // under it).
        let size = 1.5;
        let front = eye + fwd * 9.0;
        for (material, offset) in [(mat::STONE, -7.5f32), (mat::BRICK, 1.5)] {
            for row in 0..4 {
                // Running bond: odd courses shift half a block.
                let stagger = if row % 2 == 1 { 0.5 } else { 0.0 };
                for col in 0..4 {
                    let x = front.x + offset + (col as f32 + stagger) * size;
                    // Aim a little toward the wall's middle so a block hanging off
                    // the end still lands on the course below (placement snaps x).
                    let mid = front.x + offset + 1.75 * size;
                    let x = x + 0.3 * (mid - x).signum();
                    let Some(hit) = terrain.raycast(Vec3::new(x, eye.y + 8.0, front.z), Vec3::NEG_Y, 30.0) else { continue };
                    n += 1;
                    let cube = place_cube(&hit, size, eye, Align::Grid, &terrain.stones);
                    if !overlaps_stone(&cube, &terrain.stones) {
                        terrain.sculpt(cube, build_brush(material, n));
                    }
                }
            }
        }
        *stamped = true;
    }
    if !shot.taken && shot.timer > 6.0 {
        use bevy::render::view::screenshot::{Screenshot, save_to_disk};
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(shot.path.clone()));
        shot.taken = true;
    }
    if shot.timer > 7.5 {
        exit.write(AppExit::Success);
    }
}

fn spawn_player(mut commands: Commands) {
    let fp = FirstPerson {
        yaw: arg("--yaw").unwrap_or(0.0),
        pitch: arg("--pitch").unwrap_or(-0.15),
        ..default()
    };
    let x = arg("--x").unwrap_or(0.0);
    let z = arg("--z").unwrap_or(0.0);
    commands
        .spawn((Name::new("player"), fp, Transform::from_xyz(x, 120.0, z)))
        .with_children(|p| {
            p.spawn((
                FirstPersonCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: 75f32.to_radians(),
                    near: 0.05,
                    ..default()
                }),
                Transform::default(),
            ));
        });
}

fn spawn_water(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((
        Water,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(800.0, 800.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.22, 0.52, 0.72, 0.78),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.25,
            ..default()
        })),
        Transform::from_xyz(0.0, SEA_LEVEL, 0.0),
    ));
}

fn follow_water(players: Query<&Transform, With<FirstPerson>>, mut water: Query<&mut Transform, (With<Water>, Without<FirstPerson>)>) {
    let Some(p) = players.iter().next() else { return };
    for mut w in &mut water {
        w.translation.x = p.translation.x;
        w.translation.z = p.translation.z;
    }
}

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        Text::new("+"),
        TextFont { font_size: bevy::text::FontSize::Px(22.0), ..default() },
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            margin: UiRect { left: px(-6), top: px(-14), ..default() },
            ..default()
        },
    ));
    commands.spawn((
        HudText,
        Text::new(""),
        TextFont { font_size: bevy::text::FontSize::Px(15.0), ..default() },
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            bottom: px(10),
            ..default()
        },
    ));
}

fn tool_input(keys: Res<ButtonInput<KeyCode>>, scroll: Res<AccumulatedMouseScroll>, palette: Res<Palette>, mut tool: ResMut<Tool>) {
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6];
    for ((m, _), key) in palette.buildable().zip(digits) {
        if keys.just_pressed(key) {
            tool.material = m;
        }
    }
    if keys.just_pressed(KeyCode::KeyG) {
        tool.paint = !tool.paint;
    }
    if keys.just_pressed(KeyCode::KeyR) {
        tool.align = if tool.align == Align::Grid { Align::FaceMe } else { Align::Grid };
    }
    if scroll.delta.y != 0.0 {
        tool.size = (tool.size * 1.15f32.powf(scroll.delta.y.signum())).clamp(0.5, 10.0);
    }
}

fn sculpt(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursors: Query<&CursorOptions>,
    mut terrain: ResMut<Terrain>,
    mut tool: ResMut<Tool>,
    players: Query<(&FirstPerson, &Transform, &Children)>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    mut gizmos: Gizmos,
    mut was_locked: Local<bool>,
) {
    let dt = time.delta_secs();
    tool.cooldown -= dt;
    tool.build_held = if mouse.pressed(MouseButton::Right) { tool.build_held + dt } else { 0.0 };
    // The click that captures the mouse shouldn't also dig.
    let locked = cursor_locked(&cursors);
    let fresh = locked && !*was_locked;
    *was_locked = locked;
    if !locked || fresh {
        return;
    }
    let Some((fp, body, children)) = players.iter().next() else { return };
    let Some(cam) = children.iter().find_map(|c| cams.get(c).ok()) else { return };
    let Some(hit) = terrain.raycast(cam.translation(), fp.look_dir(), REACH) else { return };

    let dig = mouse.pressed(MouseButton::Left);
    let place = mouse.pressed(MouseButton::Right);
    let building = !dig && !tool.paint;

    // Building: an upright cube resting on the face you point at (sunk in a
    // little so it fuses), one flat face turned toward you.
    // Digging / painting: a sphere centered on the hit.
    let shape = if building {
        place_cube(&hit, tool.size, cam.translation(), tool.align, &terrain.stones)
    } else {
        Shape::Sphere { center: hit.point, radius: tool.size * DIG_RADIUS }
    };

    // Never build into the player: you'd end up inside the rock.
    let t = &fp.tuning;
    let feet = body.translation;
    let blocked = building
        && (shape.overlaps_capsule(feet + Vec3::Y * t.radius, feet + Vec3::Y * (t.height - t.radius), t.radius + 0.05)
            || overlaps_stone(&shape, &terrain.stones));

    match shape {
        Shape::Box { center, half, rotation } => {
            let color = if blocked { Color::srgb(1.0, 0.25, 0.2) } else { Color::srgba(1.0, 1.0, 1.0, 0.7) };
            gizmos.cube(Transform { translation: center, rotation, scale: half * 2.0 }, color);
        }
        Shape::Sphere { center, radius } => {
            let color = if dig { Color::srgb(1.0, 0.4, 0.3) } else { Color::srgb(0.9, 0.9, 0.3) };
            gizmos.sphere(Isometry3d::from_translation(center), radius, color).resolution(12);
        }
    }

    let building = building && place;
    if building && blocked {
        return;
    }
    let fire = if building {
        // A click places exactly one blob; holding repeats only after a delay.
        let click = mouse.just_pressed(MouseButton::Right);
        (click || tool.build_held >= BUILD_HOLD_DELAY) && tool.cooldown <= 0.0
    } else {
        (dig || place) && tool.cooldown <= 0.0
    };
    if !fire {
        return;
    }
    let brush = match (dig, tool.paint) {
        (true, _) => Brush::Remove,
        (false, true) => Brush::Paint(tool.material),
        (false, false) => {
            tool.placed += 1;
            build_brush(tool.material, tool.placed)
        }
    };
    if terrain.sculpt(shape, brush) {
        tool.cooldown = if building { BUILD_INTERVAL } else { DIG_INTERVAL };
    }
}

fn update_hud(
    time: Res<Time>,
    tool: Res<Tool>,
    palette: Res<Palette>,
    terrain: Res<Terrain>,
    players: Query<(&FirstPerson, &Transform)>,
    mut text: Query<&mut Text, With<HudText>>,
) {
    let Some((fp, tf)) = players.iter().next() else { return };
    let Ok(mut text) = text.single_mut() else { return };
    let names: Vec<String> = palette
        .buildable()
        .map(|(m, l)| if m == tool.material { format!("[{}]", l.name) } else { l.name.to_string() })
        .collect();
    let p = tf.translation;
    **text = format!(
        "{:.0} fps   pos {:.0} {:.0} {:.0}   chunks {} colliding {}{}\n{} {:.1}m   {}",
        1.0 / time.delta_secs().max(1e-4),
        p.x,
        p.y,
        p.z,
        terrain.chunks.len(),
        terrain.colliders.len(),
        if fp.flying { "   FLY" } else { "" },
        match (tool.paint, tool.align) {
            (true, _) => "paint",
            (false, Align::Grid) => "build (grid)",
            (false, Align::FaceMe) => "build (face me)",
        },
        tool.size,
        names.join("  "),
    );
}
