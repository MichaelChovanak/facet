//! facet demo: walk a low-poly marching-cubes world and sculpt it.
//!
//! Click: capture mouse   Esc: release   WASD/Space/Shift: move, jump, sprint
//! F: fly   LMB: dig   RMB: build   Wheel: brush size   1-6: material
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
use facet::{Brush, FacetPlugin, FirstPerson, FirstPersonCamera, Palette, Terrain, TerrainSet, mat};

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
    radius: f32,
    paint: bool,
    /// Seconds until the next dig/paint/build may fire.
    cooldown: f32,
    /// How long the build button has been held this press.
    build_held: f32,
}

/// Digging and painting repeat continuously while held.
const DIG_INTERVAL: f32 = 0.09;
/// Max build rate: one blob per click, and at most this often.
const BUILD_INTERVAL: f32 = 0.25;
/// Holding build starts repeating (at BUILD_INTERVAL) after this delay.
const BUILD_HOLD_DELAY: f32 = 0.4;

impl Default for Tool {
    fn default() -> Self {
        Self { material: mat::STONE, radius: 1.6, paint: false, cooldown: 0.0, build_held: 0.0 }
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
    players: Query<&FirstPerson>,
    mut exit: MessageWriter<AppExit>,
) {
    if !players.iter().any(|p| p.placed) {
        return;
    }
    shot.timer += time.delta_secs();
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
        tool.radius = (tool.radius * 1.15f32.powf(scroll.delta.y.signum())).clamp(0.3, 8.0);
    }
}

fn sculpt(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursors: Query<&CursorOptions>,
    mut terrain: ResMut<Terrain>,
    mut tool: ResMut<Tool>,
    players: Query<(&FirstPerson, &Children)>,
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
    let Some((fp, children)) = players.iter().next() else { return };
    let Some(cam) = children.iter().find_map(|c| cams.get(c).ok()) else { return };
    let Some(hit) = terrain.raycast(cam.translation(), fp.look_dir(), REACH) else { return };

    let dig = mouse.pressed(MouseButton::Left);
    let place = mouse.pressed(MouseButton::Right);
    // Building grows out from the face you point at; digging bites into it.
    let center = if place && !tool.paint { hit.point + hit.normal * tool.radius * 0.5 } else { hit.point };
    let color = if dig {
        Color::srgb(1.0, 0.4, 0.3)
    } else if tool.paint {
        Color::srgb(0.9, 0.9, 0.3)
    } else {
        Color::srgba(1.0, 1.0, 1.0, 0.6)
    };
    gizmos.sphere(Isometry3d::from_translation(center), tool.radius, color).resolution(12);

    let building = place && !dig && !tool.paint;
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
        (false, false) => Brush::Add(tool.material),
    };
    if terrain.sculpt(center, tool.radius, brush) {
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
        tool.radius,
        names.join("  "),
    );
}
