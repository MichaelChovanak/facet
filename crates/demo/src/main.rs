//! facet demo: walk a low-poly marching-cubes world and sculpt it.
//!
//! Click: capture mouse   Esc: release   WASD/Space/Shift: move, jump, sprint
//! F: fly   LMB: dig   RMB: build a cube   Wheel: brush size   1-6: material
//! G: paint mode (RMB recolors instead of building)
//!
//! Dev flags: --seed N, --voxel SIZE, --interp 0..1, --shot PATH [--yaw R --pitch R] (screenshot once the
//! world has loaded, then quit).

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PresentMode};
use facet::field::MaterialId;
use facet::generate::Hills;
use facet::player::cursor_locked;
use facet::{Brush, FacetPlugin, FirstPerson, FirstPersonCamera, Palette, Shape, Terrain, TerrainSet, mat};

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
    let mut plugin = FacetPlugin::new(Hills::new(seed));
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
    /// Blocks placed so far (seeds each stone's shade).
    placed: u32,
}

/// Materials that bond with grout joints: blocks placed against these get
/// mortar lines where they meet.
const MASONRY: &[MaterialId] = &[
    mat::BRICK,
    mat::CUT_STONE[0],
    mat::CUT_STONE[1],
    mat::CUT_STONE[2],
    mat::CUT_STONE[3],
];

/// Each placed block is its own stone (ids cycle 1..=255; 0 = not masonry).
fn stone_id(n: u32) -> u8 {
    (n % 255) as u8 + 1
}

/// Stone builds as cut-stone blocks (a random shade each) with grout joints;
/// brick gets grout too; everything else is a plain union.
fn build_brush(material: MaterialId, n: u32) -> Brush {
    match material {
        mat::STONE => {
            let shade = (n.wrapping_mul(2_654_435_761) >> 16) as usize % mat::CUT_STONE.len();
            Brush::Block { material: mat::CUT_STONE[shade], stone: stone_id(n), bonds: MASONRY }
        }
        mat::BRICK => Brush::Block { material: mat::BRICK, stone: stone_id(n), bonds: MASONRY },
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
        Self { material: mat::STONE, size: 1.5, paint: false, cooldown: 0.0, build_held: 0.0, placed: 0 }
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
        let right = fwd.cross(Vec3::Y);
        let rotation = Quat::from_rotation_y(fp.yaw);
        let mut n = 0;
        // A stone wall (left) and a brick wall (right), 3 high, laid in
        // running bond, all squared to the camera.
        for (material, offset) in [(mat::STONE, -5.5f32), (mat::BRICK, 2.0)] {
            let size = 1.5;
            // Measure the ground once, before any block is laid on it.
            let base = eye + fwd * 9.0 + right * (offset + size);
            let Some(ground) = terrain.raycast(base.with_y(eye.y + 4.0), Vec3::NEG_Y, 20.0) else { continue };
            for row in 0..3 {
                for col in 0..3 {
                    let stagger = if row % 2 == 1 { 0.5 } else { 0.0 };
                    let side = offset + (col as f32 + stagger) * size * 0.97;
                    let foot = eye + fwd * 9.0 + right * side;
                    let center = foot.with_y(ground.point.y + size * (0.45 + row as f32 * 0.97));
                    let cube = Shape::Box { center, half: Vec3::splat(size * 0.5), rotation };
                    n += 1;
                    terrain.sculpt(cube, build_brush(material, n));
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
        let center = hit.point + hit.normal * tool.size * 0.45;
        Shape::cube_facing(center, tool.size, cam.translation())
    } else {
        Shape::Sphere { center: hit.point, radius: tool.size * DIG_RADIUS }
    };

    // Never build into the player: you'd end up inside the rock.
    let t = &fp.tuning;
    let feet = body.translation;
    let blocked = building
        && shape.overlaps_capsule(feet + Vec3::Y * t.radius, feet + Vec3::Y * (t.height - t.radius), t.radius + 0.05);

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
        if tool.paint { "paint" } else { "build" },
        tool.size,
        names.join("  "),
    );
}
