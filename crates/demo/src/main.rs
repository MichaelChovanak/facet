//! facet demo: walk a low-poly marching-cubes world and sculpt it.
//!
//! Click: capture mouse   Esc: release   WASD/Space/Shift: move, jump, sprint
//! F: fly   Q: sword slash (alternating swings)   E: claw rake
//! You are a dungeon Core's avatar: the Core (hotbar 4) withers while you
//! carry it; hold it and RMB to seat it, and it grows a Domain (white motes)
//! where whatever dies is absorbed. R at a seated Core picks it up again.
//! You start with nothing but your fists. Whatever your strikes break off
//! (dirt, stone, a whole felled tree) goes into your inventory; beat an
//! armed villager and its weapon is yours.
//! 1-4: hotbar slot in hand (an empty slot is bare fists). Tab: inventory
//! (click an item, then a hotbar slot). A material in hand builds: RMB
//! places a block of it (using that much up), Wheel: block size.
//! The dot in the crosshair ring is your hand.
//! Fists: LMB left, RMB right; hold to wind up, release to punch.
//! Sword: hold LMB to grip and swing it with the mouse (ring turns green when
//! a technique crit is set up). Spear: hold LMB, drag out to pull back,
//! release to thrust. Bow: hold LMB and flick the mouse to pull the string
//! (it tugs back toward center), release at the peak to shoot.
//!
//! --survivors: the survivors game instead (see `survivors_ui`): no Core;
//! fight your way up a mountain valley (ahead, -Z) against the horde coming
//! down it, levelling up from what you kill.
//! You start with a sword (1), spear (2), bow (3) and your fists (4).
//!
//! Dev flags: --kit (start with every weapon and plenty of each material),
//! --slot N (start with hotbar slot N in hand), --seat (the Core starts seated ahead),
//! --seed N, --flat (flat test world), --voxel SIZE, --interp 0..1, --shot PATH [--yaw R --pitch R] (screenshot once the
//! world has loaded, then quit).


// (The settlement benchmark reports are large `json!` literals.)
#![recursion_limit = "256"]
use crate::args::{arg, flag};
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PresentMode};
use facet::field::MaterialId;
use facet::generate::Hills;
use facet::player::cursor_locked;
use facet::stats::{Died, Health, Stats};
use facet::inventory::{HOTBAR, Inventory, Item};
use facet::{Brush, FacetPlugin, Forest, TreeConfig, RayHit, Slash, SlashKind, FirstPerson, FirstPersonCamera, Shape, Terrain, TerrainSet, mat};

mod args;
mod dungeon_ui;
mod headless;
mod inventory_ui;
mod jungle;
mod living_cli;
mod living_ui;
mod settlement;
mod survivors_ui;

const SEA_LEVEL: f32 = 1.2;
const REACH: f32 = 10.0;


/// --survivors: the survivors game (`facet::survivors`).
fn survivors() -> bool {
    flag("--survivors")
}

/// Where the player starts (and comes back to): --x / --z, or the origin.
/// In survivors, mid-valley wherever --z puts you (--z -300: 300 m up it).
fn spawn_xz() -> Vec2 {
    let z = arg("--z").unwrap_or(0.0);
    let x = arg("--x").unwrap_or(if survivors() { facet::generate::valley_center(z) } else { 0.0 });
    Vec2::new(x, z)
}

fn main() {
    args::warn_unknown();
    if flag("--jungle") || flag("--island") {
        jungle::run();
        return;
    }
    // --living-shape / --living-check: headless ecosystem runs, no window.
    if living_cli::run() {
        return;
    }
    let seed = arg("--seed").unwrap_or(7);
    // --settlement: the settlement prototype instead of the Dungeon Core
    // game (see `settlement`); without it nothing below changes.
    let settlement = settlement::Options::from_args();
    // --settlement-headless: no window at all (benchmarks, recordings).
    if flag("--settlement-headless") {
        settlement::headless::run(&settlement);
        return;
    }
    // --living: the living ecosystem's observer world (see `living_ui`).
    let (living, living_setup) = match living_ui::enabled().then(|| living_ui::prepare(seed)) {
        Some((generator, setup)) => (Some(generator), Some(setup)),
        None => (None, None),
    };
    let mut app = App::new();
    // --bench SECS: fly straight ahead (streaming new terrain the whole
    // way), then print frame-time stats and quit.
    if let Some(secs) = arg::<f32>("--bench") {
        app.insert_resource(Bench { secs, ..default() });
        app.add_systems(Update, bench);
        // Time the main schedule itself (First to Last), apart from rendering.
        app.add_systems(First, |mut b: ResMut<Bench>| b.main_start = Some(std::time::Instant::now()));
        app.add_systems(Last, |mut b: ResMut<Bench>| b.main = b.main_start.map_or(0.0, |t| t.elapsed().as_secs_f32()));
        // How long PostUpdate takes to get transforms propagated: Bevy's
        // parallel propagation sometimes stalls for tens of ms (counted as
        // "stalls"; see --features trace for a full system trace).
        let mark = |k: usize| move |mut b: ResMut<Bench>| b.marks[k] = b.main_start.map_or(0.0, |t| t.elapsed().as_secs_f32());
        app.add_systems(PostUpdate, mark(0).before(bevy::transform::TransformSystems::Propagate));
        app.add_systems(PostUpdate, mark(1).after(bevy::transform::TransformSystems::Propagate));
    }
    // --bench-slash SECS: slash back and forth across fresh ground (at the
    // --str given), then print frame-time stats and where the time went.
    if let Some(secs) = arg::<f32>("--bench-slash") {
        app.insert_resource(SlashBench { secs, ..default() });
        app.add_systems(Update, bench_slash);
        app.add_systems(Last, |_: Option<Res<SlashBench>>| facet::profile::end_frame());
    }
    // --calm: no hitstop and no screen shake.
    if flag("--calm") {
        app.insert_resource(facet::impact::Feel::calm());
    }
    if let Some(path) = arg::<String>("--shot") {
        app.insert_resource(AutoShot { path, timer: 0.0, taken: false, count: 0 });
        app.add_systems(Update, auto_shot);
    }
    // Assets (Blender models: assets/models) from the repo's assets/,
    // wherever the binary runs from.
    let assets = AssetPlugin { file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into(), ..default() };
    // --headless: no window, no renderer (see `headless`).
    if headless::enabled() {
        app.add_plugins(headless::plugins(assets));
    } else {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "facet".into(),
                // (No vsync for unattended runs: benches, and screenshots,
                // which otherwise stall while the display sleeps.)
                present_mode: if arg::<f32>("--bench").is_some() || arg::<f32>("--bench-slash").is_some() || arg::<String>("--shot").is_some() || arg::<f32>("--settlement-bench").is_some() { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                ..default()
            }),
            ..default()
        })
        .set(assets));
    }
    app
        .add_plugins(terrain_plugin(seed, living))
        .init_resource::<Tool>()
        .add_systems(Startup, (spawn_player, spawn_hud))
        .add_systems(PostStartup, spawn_models);
    if flag("--plant-gallery") {
        app.add_systems(Startup, |mut palette: ResMut<facet::palette::Palette>| facet::living::set_colors(&facet::living::ecosystem::Tuning::shipped(), &mut palette));
    }
    // (The living world is watched, not played: no hotbar or inventory.)
    if !living_ui::enabled() {
        app.add_plugins(inventory_ui::InventoryUiPlugin);
    }
    if let Some(setup) = living_setup {
        app.add_plugins((facet::living::LivingPlugin::new(setup), living_ui::LivingUiPlugin)).add_systems(Startup, spawn_water);
    } else if settlement.enabled {
        settlement::install(&mut app, &settlement);
    } else if survivors() {
        app.add_plugins(survivors_ui::SurvivorsUiPlugin);
    } else {
        app.add_plugins(dungeon_ui::DungeonUiPlugin).add_systems(Startup, spawn_water).add_systems(PostStartup, spawn_creatures);
    }
    app
        .add_systems(Update, wave_models)
        .add_systems(Update, respawn)
        .add_systems(Update, (hold_item, tool_input, sculpt, strike, follow_water, update_hud, place_crosshair).chain().after(TerrainSet));
    // --fixed HZ / --headless: fixed steps, for runs that repeat.
    if let Some(hz) = headless::fixed_hz() {
        headless::fix_steps(&mut app, hz);
    }
    match headless::fixed_hz() {
        Some(hz) if headless::enabled() => headless::run(app, hz),
        _ => {
            app.run();
        }
    }
}

/// Voxel size sets the facet scale: bigger voxels = bigger, flatter triangles.
fn terrain_plugin(seed: u32, living: Option<facet::living::Living>) -> FacetPlugin {
    let mut plugin = if let Some(generator) = living {
        // The Living map: its trees are the Greening's plants (none before it).
        let trees = TreeConfig { seed, planted: Some(generator.planter()), stale: Some(generator.stale.clone()), ..TreeConfig::default() };
        let mut p = FacetPlugin::new(Forest::new(generator, trees));
        p.gameplay = facet::Gameplay::Living;
        p
    } else if flag("--plant-gallery") {
        // --plant-gallery [--gallery-extra N]: every founder variant of the
        // living world's plants at full height, one row per Form on flat
        // ground ahead of the spawn, each with N drifted copies beside it.
        let t = facet::living::ecosystem::Tuning::shipped();
        let plants = facet::living::gallery(&t, 2.2, 12.0, arg("--gallery-extra").unwrap_or(1), 0.12);
        let planted: facet::trees::Planted = std::sync::Arc::new(move |region| plants.iter().filter(|p| facet::trees::region_of(p.root) == region).copied().collect());
        FacetPlugin::new(Forest::new(facet::generate::Flat { height: 2.2 }, TreeConfig { seed, planted: Some(planted), ..TreeConfig::default() }))
    } else if let Some(n) = arg::<u32>("--specimens") {
        // --specimens N [--species broadleaf|pine|palm] [--age A] [--dist D]:
        // N trees of one species (seeds 1..=N, A years old) in a row on flat
        // ground, D m ahead of the spawn, for judging a tree design.
        // --ages A,B,..: instead one tree (seed N) at each age, in a row.
        use facet::trees::Species;
        let species = match arg::<String>("--species").as_deref() {
            Some("pine") => Species::Pine,
            Some("palm") => Species::Palm,
            _ => Species::Broadleaf,
        };
        let dist = arg("--dist").unwrap_or(16.0);
        let trees: Vec<(u32, f32)> = match arg::<String>("--ages") {
            Some(ages) => ages.split(',').filter_map(|a| a.parse().ok()).map(|a| (n, a)).collect(),
            None => (1..=n).map(|seed| (seed, arg("--age").unwrap_or(40.0))).collect(),
        };
        // Spaced by their crowns (~7-10 m at 40 years, wider with age), so
        // none crowds out its neighbour.
        let width = |age: f32| 11.0 * facet::trees::height_at(age) / 9.0 + 3.0;
        let total: f32 = trees.iter().map(|(_, a)| width(*a)).sum();
        let mut x = -total * 0.5;
        let specimens = trees
            .iter()
            .map(|&(seed, age)| {
                x += width(age);
                (species, Vec2::new(x - width(age) * 0.5, -dist), seed, age)
            })
            .collect();
        FacetPlugin::new(Forest::new(facet::generate::Flat { height: 2.2 }, TreeConfig { seed, specimens, ..TreeConfig::default() }))
    } else if settlement::enabled() {
        // Settlement mode: a small flat map, no Core, raids or waves.
        let mut p = FacetPlugin::new(facet::generate::Flat { height: settlement::scene::GROUND });
        p.gameplay = facet::Gameplay::Settlement;
        p
    } else if survivors() {
        // Survivors: a mountain valley up -Z, open woods (half the trees) on
        // its floor, a clearing at the spawn.
        let trees = TreeConfig { seed, density: arg("--trees").unwrap_or(0.5), clearings: vec![(spawn_xz(), 10.0)], shore: SEA_LEVEL + 0.3, ..TreeConfig::default() };
        let mut p = FacetPlugin::new(Forest::new(facet::generate::Valley::new(seed), trees));
        p.gameplay = facet::Gameplay::Survivors;
        p
    } else if flag("--flat") || arg::<String>("--model").is_some() {
        FacetPlugin::new(facet::generate::Flat { height: 2.2 })
    } else {
        // Trees everywhere but a clearing around the spawn (where the demos'
        // creatures and sparring partners stand) and the sea. --trees D
        // scales the density.
        let spawn = Vec2::new(arg("--x").unwrap_or(0.0), arg("--z").unwrap_or(0.0));
        let trees = TreeConfig { seed, density: arg("--trees").unwrap_or(1.0), clearings: vec![(spawn, 7.0)], shore: SEA_LEVEL + 0.3, ..TreeConfig::default() };
        FacetPlugin::new(Forest::new(Hills::new(seed), trees))
    };
    if let Some(voxel) = arg::<f32>("--voxel").filter(|v| v.is_finite() && *v > 0.0) {
        plugin.config.refine(plugin.settings.voxel_size, voxel);
        plugin.settings.voxel_size = voxel;
    }
    plugin.settings.interpolation = arg("--interp").unwrap_or(plugin.settings.interpolation);
    // Fixed steps wait for the terrain they ask for (see `headless`).
    plugin.config.blocking = headless::fixed_hz().is_some();
    plugin
}

#[derive(Resource)]
struct Tool {
    /// The material in hand (when `Combat::enabled` is off).
    material: MaterialId,
    /// Cube edge length.
    size: f32,
    /// Seconds until the next build may fire.
    cooldown: f32,
    /// How long the build button has been held this press.
    build_held: f32,
    /// Blocks placed so far (each one is a new stone).
    placed: u32,
    /// Strikes so far (sword swings alternate direction).
    swings: u32,
}

/// The block a build click places: upright, one flat face turned toward
/// the viewer, resting on the face you aim at (sunk in a little so it fuses).
fn place_block(hit: &RayHit, size: f32, eye: Vec3) -> Shape {
    Shape::cube_facing(hit.point + hit.normal * size * 0.45, size, eye)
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

/// Max build rate: one blob per click, and at most this often.
const BUILD_INTERVAL: f32 = 0.25;
/// Holding build starts repeating (at BUILD_INTERVAL) after this delay.
const BUILD_HOLD_DELAY: f32 = 0.4;

impl Default for Tool {
    fn default() -> Self {
        Self { material: mat::STONE, size: 1.0, cooldown: 0.0, build_held: 0.0, placed: 0, swings: 0 }
    }
}

#[derive(Component)]
struct Water;

#[derive(Component)]
struct HudText;

#[derive(Resource, Default)]
struct Bench {
    secs: f32,
    timer: f32,
    /// Frame times (s) while standing still after loading, then while flying.
    still: Vec<f32>,
    flying: Vec<f32>,
    /// Frames whose transform propagation took over 8 ms.
    stalls: usize,
    /// When this frame's main schedule began, and how long the last one took.
    main_start: Option<std::time::Instant>,
    main: f32,
    /// Into the frame (s): PostUpdate under way, transforms propagated.
    marks: [f32; 2],
}

/// Wait 4 s for the world to load, measure 3 s standing, then fly at 15 m/s
/// (`--bench-speed M`: at M m/s, e.g. 6 for a sprint) a few meters over the
/// ground. Frames over 25 ms are logged with where their time went.
fn bench(time: Res<Time>, mut b: ResMut<Bench>, terrain: Res<Terrain>, mut players: Query<(&mut FirstPerson, &mut Transform)>, mut exit: MessageWriter<AppExit>) {
    let Some((mut fp, mut tf)) = players.iter_mut().find(|(p, _)| p.placed) else { return };
    let dt = time.delta_secs();
    b.timer += dt;
    if b.timer < 4.0 {
        return;
    }
    if b.still.is_empty() {
        facet::profile::enable();
    }
    facet::profile::end_frame();
    let propagate = b.marks[1] - b.marks[0];
    if propagate > 0.008 {
        b.stalls += 1;
    }
    if dt > 0.025 {
        println!("SPIKE {:.1} ms (main schedule {:.1} ms, transforms {:.1} ms) at {:.2} s; last frame: {}", dt * 1e3, b.main * 1e3, propagate * 1e3, b.timer - 4.0, facet::profile::last_frame());
    }
    if b.timer < 7.0 {
        b.still.push(dt);
        return;
    }
    fp.flying = true;
    fp.velocity = Vec3::ZERO;
    let fwd = Quat::from_rotation_y(fp.yaw) * Vec3::NEG_Z;
    tf.translation += fwd * arg("--bench-speed").unwrap_or(15.0) * dt;
    // Skim the ground, as walking would.
    if let Some(hit) = terrain.raycast(tf.translation + Vec3::Y * 60.0, Vec3::NEG_Y, 200.0) {
        tf.translation.y += (hit.point.y.max(1.2) + 1.0 - tf.translation.y) * (5.0 * dt).min(1.0);
    }
    b.flying.push(dt);
    if b.timer > 7.0 + b.secs {
        let stats = |name: &str, v: &[f32]| {
            let mut v = v.to_vec();
            v.sort_by(f32::total_cmp);
            let avg = v.iter().sum::<f32>() / v.len() as f32;
            let p99 = v[(v.len() as f32 * 0.99) as usize..].first().copied().unwrap_or(0.0);
            println!("BENCH {name}: {} frames, avg {:.2} ms ({:.0} fps), p99 {:.2} ms, worst {:.2} ms", v.len(), avg * 1e3, 1.0 / avg, p99 * 1e3, v.last().unwrap() * 1e3);
        };
        stats("still", &b.still);
        stats("flying", &b.flying);
        println!("BENCH transform stalls (> 8 ms): {}; frames over 25 ms: {}", b.stalls, b.still.iter().chain(&b.flying).filter(|&&t| t > 0.025).count());
        print!("{}", facet::profile::report(b.still.len() + b.flying.len()));
        exit.write(AppExit::Success);
    }
}

#[derive(Resource, Default)]
struct SlashBench {
    secs: f32,
    timer: f32,
    frames: Vec<f32>,
    /// Most particles alive at once.
    particles: usize,
}

/// Wait 4 s for the world to load, then slash for `secs`: each second, wind
/// the hand out to one side and sweep a gripped slash across to the other
/// (the camera turning with it), alternating sides and turning a little
/// each time so it keeps finding fresh ground.
fn bench_slash(
    time: Res<Time>,
    mut b: ResMut<SlashBench>,
    mut combat: ResMut<facet::combat::Combat>,
    mut players: Query<&mut FirstPerson>,
    particles: Query<(), With<facet::debris::Particle>>,
    mut exit: MessageWriter<AppExit>,
) {
    use facet::combat::{ENGAGED_LOOK_SCALE, HAND_SENSITIVITY, ScriptedInput, WeaponKind};
    let Some(mut fp) = players.iter_mut().find(|p| p.placed) else { return };
    let dt = time.delta_secs();
    b.timer += dt;
    if b.timer < 4.0 {
        fp.pitch = -0.35;
        return;
    }
    if b.frames.is_empty() {
        facet::profile::enable();
        combat.enabled = true;
        combat.equip(WeaponKind::Sword);
    }
    b.frames.push(dt);
    if dt > 0.025 {
        println!("SPIKE {:.1} ms at {:.2} s; last frame: {}", dt * 1e3, b.timer - 4.0, facet::profile::last_frame());
    }
    b.particles = b.particles.max(particles.iter().count());
    let t = b.timer - 4.0;
    let (n, f) = (t.floor(), t.fract());
    let side = if n as i32 % 2 == 0 { 1.0 } else { -1.0 };
    let speed = 0.55 / HAND_SENSITIVITY * dt;
    let input = match f {
        f if f < 0.25 => ScriptedInput { mouse: Vec2::new(-side * 2.0, 0.0) * speed, lmb: false, rmb: false },
        f if f < 0.85 => ScriptedInput { mouse: Vec2::new(side * 1.5, 0.0) * speed, lmb: true, rmb: false },
        _ => ScriptedInput { mouse: Vec2::ZERO, lmb: false, rmb: false },
    };
    if input.lmb {
        fp.yaw -= input.mouse.x * fp.tuning.mouse_sensitivity * ENGAGED_LOOK_SCALE;
    } else if f >= 0.85 {
        fp.yaw += 0.6 * dt / 0.15 * side;
    }
    combat.script = Some(input);
    if t > b.secs {
        let mut v = b.frames.clone();
        v.sort_by(f32::total_cmp);
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let p99 = v[(v.len() as f32 * 0.99) as usize..].first().copied().unwrap_or(0.0);
        println!(
            "BENCH slash (STR {}): {} frames, avg {:.2} ms ({:.0} fps), p99 {:.2} ms, worst {:.2} ms, peak particles {}",
            arg::<u32>("--str").unwrap_or(10),
            v.len(),
            avg * 1e3,
            1.0 / avg,
            p99 * 1e3,
            v.last().unwrap() * 1e3,
            b.particles
        );
        print!("{}", facet::profile::report(v.len()));
        exit.write(AppExit::Success);
    }
}

#[derive(Resource)]
struct AutoShot {
    path: String,
    timer: f32,
    taken: bool,
    /// Screenshots taken so far (--burst N takes N, 0.2 s apart).
    count: u32,
}

/// Wait for the player to land and chunks to finish meshing, then capture.
fn auto_shot(
    mut commands: Commands,
    time: Res<Time>,
    mut shot: ResMut<AutoShot>,
    real: Res<Time<Real>>,
    mut players: Query<(&mut FirstPerson, &Transform)>,
    mut terrain: ResMut<Terrain>,
    mut exit: MessageWriter<AppExit>,
    mut stamped: Local<bool>,
    mut felled: Local<bool>,
    mut combat: ResMut<facet::combat::Combat>,
) {
    let Some((mut fp, body)) = players.iter_mut().find(|(p, _)| p.placed) else { return };
    // (Real time: a paused game, a level's cards up, still gets its shot.)
    shot.timer += real.delta_secs();
    // --stamp: build a few cubes ahead of the camera to eyeball the brush.
    if !*stamped && shot.timer > 1.0 && flag("--stamp") {
        let eye = body.translation + Vec3::Y * fp.eye_height();
        let fwd = Quat::from_rotation_y(fp.yaw) * Vec3::NEG_Z;
        let mut n = 0;
        // A stone wall (left) and a brick wall (right): 3 staggered courses of
        // face-me blocks, each overlapping its neighbours a little, so the
        // seams between stones can be judged.
        let size = 1.5;
        let front = eye + fwd * 9.0;
        for (material, offset) in [(mat::STONE, -7.5f32), (mat::BRICK, 1.5)] {
            let Some(ground) = terrain.raycast(Vec3::new(front.x + offset + 2.0, eye.y + 8.0, front.z), Vec3::NEG_Y, 30.0) else { continue };
            for row in 0..3 {
                let stagger = if row % 2 == 1 { 0.5 } else { 0.0 };
                for col in 0..4 {
                    let x = front.x + offset + (col as f32 + stagger) * size * 0.92;
                    let center = Vec3::new(x, ground.point.y + size * (0.42 + row as f32 * 0.92), front.z);
                    n += 1;
                    terrain.sculpt(Shape::cube_facing(center, size, eye), build_brush(material, n));
                }
            }
        }
        // Strike them: a sword gash on the stone wall, claws on the brick wall,
        // and one of each on the ground in front, as a player would (ray from
        // the eye, mark laid along the struck surface).
        let cam_right = Quat::from_rotation_y(fp.yaw) * Vec3::X;
        let screen = |deg: f32| cam_right * deg.to_radians().cos() + Vec3::Y * deg.to_radians().sin();
        let targets = [
            (SlashKind::Sword, Vec3::new(front.x - 7.5 + 2.2, eye.y + 0.3, front.z), screen(30.0)),
            (SlashKind::Claws { count: 3 }, Vec3::new(front.x + 1.5 + 2.2, eye.y + 0.3, front.z), screen(75.0)),
            (SlashKind::Sword, eye + fwd * 4.5 + cam_right * -2.0 - Vec3::Y * 1.6, screen(-20.0)),
            (SlashKind::Claws { count: 3 }, eye + fwd * 4.5 + cam_right * 2.0 - Vec3::Y * 1.6, screen(80.0)),
        ];
        for (kind, target, swing) in targets {
            if let Some(hit) = terrain.raycast(eye, (target - eye).normalize(), 30.0) {
                terrain.sculpt(slash_at(kind, &hit, swing, 1.5), Brush::Remove);
            }
        }
        *stamped = true;
    }
    // --fell: just before the screenshots, chop clean through whatever tree
    // the crosshair is on (to watch it burst).
    if !*felled && shot.timer > 5.9 && flag("--fell") {
        let eye = body.translation + Vec3::Y * fp.eye_height();
        if let Some(hit) = terrain.raycast(eye, fp.look_dir(), 40.0) {
            let cut = Shape::Box { center: hit.point - hit.normal * 0.3, half: Vec3::new(0.9, 0.3, 0.9), rotation: Quat::IDENTITY };
            terrain.sculpt(cut, Brush::Remove);
        }
        *felled = true;
    }
    // --swing / --thrust / --draw / --punch / --hook / --backhand: scripted
    // sword / spear / bow / fists use, for screenshots.
    let scripted = flag;
    if ["--swing", "--sweep", "--thrust", "--draw", "--punch", "--hook", "--backhand"].iter().any(|f| scripted(f)) {
        use facet::combat::{ScriptedInput, WeaponKind};
        let weapon = if scripted("--thrust") {
            WeaponKind::Spear
        } else if scripted("--draw") {
            WeaponKind::Bow
        } else if scripted("--punch") || scripted("--hook") || scripted("--backhand") {
            WeaponKind::Fists
        } else {
            WeaponKind::Sword
        };
        if !combat.enabled || combat.weapon != weapon {
            combat.enabled = true;
            combat.equip(weapon);
        }
        let t = shot.timer - 5.5;
        // Pixels per frame that move the hand ~0.55 m per second.
        let speed = 0.55 / facet::combat::HAND_SENSITIVITY * time.delta_secs();
        combat.script = Some(match weapon {
            // Move the hand up-right, grip, then sweep down-left.
            // --sweep: out to the left, then a level cut across to the right.
            WeaponKind::Sword if scripted("--sweep") => ScriptedInput { mouse: Vec2::new(if t < 0.0 { -1.0 } else { 1.5 }, 0.0) * speed, lmb: (0.0..0.8).contains(&t), rmb: false },
            WeaponKind::Sword if t < 0.0 => ScriptedInput { mouse: Vec2::new(1.0, -1.0) * speed, lmb: false, rmb: false },
            WeaponKind::Sword => ScriptedInput { mouse: Vec2::new(-1.0, 1.0) * speed * 0.8, lmb: t < 1.2, rmb: false },
            // Pull the spear back down-right, then let go.
            WeaponKind::Spear => ScriptedInput { mouse: if t > 0.0 && t < 0.4 { Vec2::new(0.6, 1.0) * speed } else { Vec2::ZERO }, lmb: t > 0.0 && t < 0.5, rmb: false },
            // Flick the hand down-right while drawing, release at the peak.
            WeaponKind::Bow => ScriptedInput { mouse: if t > 0.0 && t < 0.25 { Vec2::new(0.5, 1.0) * speed * 3.0 } else { Vec2::ZERO }, lmb: t > 0.0 && t < 0.3, rmb: false },
            // --punch: a charged left jab. --hook: a right hook (dot dragged
            // left). --backhand: a right backhand (dot dragged right).
            WeaponKind::Fists if scripted("--hook") || scripted("--backhand") => {
                let dir = if scripted("--hook") { -1.0 } else { 1.0 };
                ScriptedInput { mouse: if (0.0..0.2).contains(&t) { Vec2::new(dir * 3.0, 0.0) * speed } else { Vec2::ZERO }, lmb: false, rmb: (0.0..0.42).contains(&t) }
            }
            WeaponKind::Fists => ScriptedInput { mouse: Vec2::ZERO, lmb: (0.0..0.5).contains(&t), rmb: false },
        });
        // The camera turns with the mouse too (slowed while engaged), as it
        // would under a real hand.
        if let Some(s) = combat.script
            && combat.engaged()
        {
            let k = fp.tuning.mouse_sensitivity * facet::combat::ENGAGED_LOOK_SCALE;
            fp.yaw -= s.mouse.x * k;
            fp.pitch = (fp.pitch - s.mouse.y * k).clamp(-1.5, 1.5);
        }
    }
    let burst: u32 = arg("--burst").unwrap_or(1);
    if !shot.taken && shot.timer > arg("--shot-delay").unwrap_or(6.0) + shot.count as f32 * arg("--shot-every").unwrap_or(0.2) {
        use bevy::render::view::screenshot::{Screenshot, save_to_disk};
        let path = if burst > 1 { shot.path.replace(".png", &format!("_{:02}.png", shot.count)) } else { shot.path.clone() };
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        shot.count += 1;
        shot.taken = shot.count >= burst;
    }
    // (A moment after the last shot, so it gets written.)
    if shot.taken && shot.timer > arg("--shot-delay").unwrap_or(6.0) + burst as f32 * arg("--shot-every").unwrap_or(0.2) + 1.5 {
        exit.write(AppExit::Success);
    }
}

/// Out of health: back to the spawn point (dropping in again), healed.
fn respawn(mut died: MessageReader<Died>, mut players: Query<(&mut FirstPerson, &mut Transform, &mut Health)>) {
    for d in died.read() {
        let Ok((mut fp, mut tf, mut h)) = players.get_mut(d.entity) else { continue };
        let at = spawn_xz();
        tf.translation = Vec3::new(at.x, 120.0, at.y);
        fp.velocity = Vec3::ZERO;
        fp.placed = false;
        *h = Health::full(h.max);
    }
}

/// Nothing but your fists, or with --kit every weapon in the hotbar and
/// plenty of each material.
fn starting_kit() -> Inventory {
    let mut inv = Inventory::default();
    if flag("--kit") {
        for item in [Item::WoodenSword, Item::WoodenSpear, Item::Sword, Item::Spear, Item::Bow] {
            inv.add(item, 1);
        }
        for item in [Item::Stone, Item::Dirt, Item::Wood, Item::Brick] {
            inv.add(item, 5000);
        }
        inv.hotbar = [None, Some(Item::WoodenSword), Some(Item::Stone), None];
    }
    // Survivors: a weapon a slot, and fists.
    if survivors() {
        for item in [Item::Sword, Item::Spear, Item::Bow] {
            inv.add(item, 1);
        }
        inv.hotbar = [Some(Item::Sword), Some(Item::Spear), Some(Item::Bow), None];
    }
    // The dungeon Core: yours to carry until you seat it (not in the
    // settlement or survivors, which have none).
    if !settlement::enabled() && !survivors() && !living_ui::enabled() {
        inv.add(Item::Core, 1);
        inv.assign(HOTBAR - 1, Some(Item::Core));
    }
    // --slot N: start with hotbar slot N (1-4) in hand.
    inv.selected = arg::<usize>("--slot").unwrap_or(1).clamp(1, HOTBAR) - 1;
    inv
}

fn spawn_player(mut commands: Commands) {
    let fp = FirstPerson {
        yaw: arg("--yaw").unwrap_or(0.0),
        pitch: arg("--pitch").unwrap_or(-0.15),
        // --third: start with the camera over the shoulder (V toggles).
        third_person: flag("--third"),
        ..default()
    };
    let Vec2 { x, y: z } = spawn_xz();
    // --str / --dex / --vit / --end / --int / --wis N: the player's stats
    // (10 is average).
    let stats = Stats::all(["--str", "--dex", "--vit", "--end", "--int", "--wis"].map(|s| arg(s).unwrap_or(10)));
    commands
        .spawn((Name::new("player"), fp, Transform::from_xyz(x, 120.0, z), stats, Health::full(stats.max_health()), starting_kit()))
        .with_children(|p| {
            p.spawn((
                FirstPersonCamera,
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: FOV.to_radians(),
                    near: 0.05,
                    ..default()
                }),
                Transform::default(),
            ));
        });
}

/// --model NAME[,NAME..]: Blender models (assets/models/NAME.glb) in a
/// row on flat ground --dist D m ahead (default 4), facing the camera
/// (--face R turns them, radians). --wave swings their arms (bones
/// `upper_arm.L/R`), to show the joints are tied to code.
fn spawn_models(mut commands: Commands, assets: Res<AssetServer>) {
    let Some(names) = arg::<String>("--model") else {
        return;
    };
    let (x0, z0) = (arg("--x").unwrap_or(0.0), arg("--z").unwrap_or(0.0));
    let names: Vec<&str> = names.split(',').collect();
    for (i, name) in names.iter().enumerate() {
        let x = (i as f32 - (names.len() - 1) as f32 * 0.5) * 1.6;
        let at = Vec3::new(x0 + x, 2.2, z0 - arg("--dist").unwrap_or(4.0));
        let facing = Quat::from_rotation_y(std::f32::consts::PI + arg("--face").unwrap_or(0.0));
        facet::model::spawn_model(&mut commands, &assets, name, Transform::from_translation(at).with_rotation(facing));
    }
}

/// --wave: swing the models' arms out and back from their rest pose.
fn wave_models(time: Res<Time>, models: Query<&facet::model::ModelJoints>, mut joints: Query<(&facet::model::Joint, &mut Transform)>) {
    if !flag("--wave") {
        return;
    }
    let swing = 0.9 * (time.elapsed_secs() * 2.0).sin().max(0.0);
    for model in &models {
        // (Blender's .L is the model's left: -X in Facet's axes.)
        for (bone, side) in [("upper_arm.L", -1.0), ("upper_arm.R", 1.0)] {
            if let Some((joint, mut tf)) = model.get(bone).and_then(|e| joints.get_mut(e).ok()) {
                tf.rotation = joint.posed(Quat::from_rotation_z(swing * side));
            }
        }
    }
}

/// A few wild slimes a little way out.
fn spawn_creatures(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    humans: Res<facet::human::HumanAssets>,
    slimes: Res<facet::slime::SlimeAssets>,
    beasts: Res<facet::beast::BeastAssets>,
) {
    let x0 = arg("--x").unwrap_or(0.0);
    let z0 = arg("--z").unwrap_or(0.0);
    let mut rng = facet::lowpoly::Rng(arg("--seed").unwrap_or(7u32) * 7919 + 13);
    // --empty: nobody about (for portraits).
    if flag("--empty") {
        return;
    }
    // --duel: one big slime right in front of the player (for testing combat).
    if flag("--duel") {
        facet::slime::spawn_slime(&mut commands, &mut meshes, &slimes, Vec3::new(x0, 60.0, z0 - 2.2), 1.3, 101);
        return;
    }
    // --spar: an armed human drilling its pre-designed strikes (forward, up,
    // down) on a training dummy, side-on to the camera (--weapon spear for a
    // spear).
    if flag("--spar") {
        let weapon = match arg::<String>("--weapon").as_deref() {
            Some("spear") => facet::combat::WeaponKind::Spear,
            Some("fists") => facet::combat::WeaponKind::Fists,
            _ => facet::combat::WeaponKind::Sword,
        };
        let dist = arg("--dist").unwrap_or(3.2);
        // --around R turns the pair R radians about their midpoint (0: side-on).
        let around: f32 = arg("--around").unwrap_or(0.0);
        let off = Vec3::new(around.cos(), 0.0, around.sin()) * 0.55;
        let mid = Vec3::new(x0, 60.0, z0 - dist);
        let at = mid - off;
        let look = facet::human::HumanLook::random(&mut rng);
        let e = facet::human::spawn_human(&mut commands, &mut meshes, &humans, at, look, 0.0, 1);
        let mut c = facet::creature::Creature::new(at.with_y(0.0), 0.0, 1.4, 1);
        c.yaw = -std::f32::consts::FRAC_PI_2;
        c.pause = 1e9;
        commands.entity(e).insert(c);
        // --spar-str N: the sparring partner's STR.
        if let Some(s) = arg::<u32>("--spar-str") {
            commands.entity(e).insert(Stats::new(s, 10, 10));
        }
        facet::human::arm_human(&mut commands, e, &humans, weapon, 1);
        // Cycle through the pre-designed strikes at a forward, up and down aim.
        commands.queue(move |world: &mut World| {
            if let Some(mut armed) = world.get_mut::<facet::armed::Armed>(e) {
                armed.drill = true;
                // --strike NAME starts the drill at that strike (e.g. stab).
                if let Some(name) = arg::<String>("--strike") {
                    armed.drill_from(&name);
                }
            }
        });
        // The dummy: a post with a crossbar.
        let mut b = facet::lowpoly::MeshBuilder::new();
        let wood = Color::srgb(0.5, 0.36, 0.22);
        b.prism(Vec3::ZERO, Vec3::Y * 1.55, 0.09, 0.08, 7, 1.0, wood);
        b.prism(Vec3::new(-0.35, 1.25, 0.0), Vec3::new(0.35, 1.25, 0.0), 0.05, 0.05, 6, 1.0, wood);
        b.blob(Vec3::Y * 1.6, Vec3::new(0.11, 0.13, 0.11), 0.06, 3, Color::srgb(0.78, 0.68, 0.45), |_| true);
        let post = mid + off;
        let mut dummy = facet::creature::Creature::new(post.with_y(0.0), 0.0, 0.0, 99);
        dummy.pause = 1e9;
        commands.spawn((
            Mesh3d(meshes.add(b.build())),
            MeshMaterial3d(humans.material.clone()),
            Transform::from_translation(post),
            Visibility::Hidden,
            dummy,
            facet::combat::Hittable { radius: 0.2, height: 1.7 },
            facet::combat::Foe,
        ));
        return;
    }
    // --styles: five villagers in a row facing the camera (for comparing looks).
    if flag("--styles") {
        let headgear = arg::<String>("--headgear").and_then(|n| facet::human::Headgear::from_name(&n));
        for i in 0..5 {
            let x = (i as f32 - 2.0) * 1.15;
            let mut look = facet::human::HumanLook::random(&mut rng);
            if let Some(h) = headgear {
                look = look.with_headgear(h);
            }
            // (A lizard's head comes with the lizard's body.)
            if headgear == Some(facet::human::Headgear::Lizard) {
                look = facet::human::HumanLook::lizard(&mut rng);
            }
            let at = Vec3::new(x0 + x, 60.0, z0 - arg("--dist").unwrap_or(4.5));
            let e = facet::human::spawn_human(&mut commands, &mut meshes, &humans, at, look, 0.0, i as u32 + 1);
            let mut c = facet::creature::Creature::new(at.with_y(0.0), 0.0, 0.0, i as u32 + 1);
            // --face R turns them (radians) to show the side.
            c.yaw = std::f32::consts::PI + arg("--face").unwrap_or(0.0);
            c.pause = 1e9;
            commands.entity(e).insert(c);
        }
        return;
    }
    // --beasts: the beasts in a row facing the camera, standing still (for
    // screenshots; --face R turns them; --hunt: and coming for you).
    if flag("--beasts") {
        use facet::beast::{Beast, spawn_boar, spawn_rat, spawn_toad, spawn_wolf};
        let hunt = flag("--hunt");
        let dist = arg("--dist").unwrap_or(4.5);
        // (--face R turns them, radians.)
        let face = arg("--face").unwrap_or(0.0);
        let row: [(f32, Entity); 4] = [
            (-2.4, spawn_wolf(&mut commands, &mut meshes, &beasts, Vec3::new(x0 - 2.4, 60.0, z0 - dist), 1.0, 11, false)),
            (-0.9, spawn_rat(&mut commands, &mut meshes, &beasts, Vec3::new(x0 - 0.9, 60.0, z0 - dist), 1.0, 12)),
            (0.6, spawn_boar(&mut commands, &mut meshes, &beasts, Vec3::new(x0 + 0.6, 60.0, z0 - dist), 1.0, 13)),
            (2.3, spawn_toad(&mut commands, &mut meshes, &beasts, Vec3::new(x0 + 2.3, 60.0, z0 - dist), 1.0, 14)),
        ];
        for (x, e) in row {
            let home = Vec3::new(x0 + x, 0.0, z0 - dist);
            commands.queue(move |world: &mut World| {
                if let Some(mut c) = world.get_mut::<facet::creature::Creature>(e) {
                    c.yaw = std::f32::consts::PI + face;
                    c.pause = 1e9;
                    c.home = home;
                    c.wander_radius = 0.0;
                }
                if !hunt && let Some(mut b) = world.get_mut::<Beast>(e) {
                    b.aggro = 0.0;
                }
            });
        }
        return;
    }
    // --lineup: three villagers standing still facing the camera, and a
    // slime close by (for screenshots).
    if flag("--lineup") {
        for (i, x) in [-1.3f32, 0.0, 1.3].into_iter().enumerate() {
            let look = facet::human::HumanLook::random(&mut rng);
            let e = facet::human::spawn_human(&mut commands, &mut meshes, &humans, Vec3::new(x0 + x, 60.0, z0 - 4.0), look, 0.0, i as u32 + 1);
            let mut c = facet::creature::Creature::new(Vec3::new(x0 + x, 0.0, z0 - 4.0), 0.0, 0.0, i as u32 + 1);
            c.yaw = std::f32::consts::PI;
            c.pause = 1e9;
            commands.entity(e).insert(c);
        }
        // The slime crawls across the view (left to right) so its profile shows.
        let e = facet::slime::spawn_slime(&mut commands, &mut meshes, &slimes, Vec3::new(x0 - 3.5, 60.0, z0 - 2.6), 1.0, 101);
        let goal = Vec3::new(x0 + 8.0, 0.0, z0 - 2.6);
        let mut c = facet::creature::Creature::new(goal, 0.0, 1.0, 101);
        c.driven = true;
        c.pause = 1e9;
        c.target = Some(goal);
        commands.entity(e).insert(c);
        // Ignore the player so it keeps crawling across.
        commands.queue(move |world: &mut World| {
            if let Some(mut slime) = world.get_mut::<facet::slime::Slime>(e) {
                slime.aggro_range = 0.0;
            }
        });
        return;
    }
    // A few wild slimes about (the first the Core can learn). Humans come
    // as raiders.
    for (i, (x, z, size)) in [(-4.0, -15.0, 1.0), (5.0, -17.0, 0.8), (11.0, -11.0, 1.25)].into_iter().enumerate() {
        facet::slime::spawn_slime(&mut commands, &mut meshes, &slimes, Vec3::new(x0 + x, 60.0, z0 + z), size, i as u32 + 101);
    }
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
        Ring,
        Node {
            position_type: PositionType::Absolute,
            width: px(RING_R * 2.0),
            height: px(RING_R * 2.0),
            border: UiRect::all(px(1.5)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.5)),
        Visibility::Hidden,
    ));
    commands.spawn((
        HandDot,
        Node { position_type: PositionType::Absolute, width: px(DOT_R * 2.0), height: px(DOT_R * 2.0), border_radius: BorderRadius::MAX, ..default() },
        BackgroundColor(Color::WHITE),
        Visibility::Hidden,
    ));
    commands.spawn((
        ChargeBar,
        Node { position_type: PositionType::Absolute, width: px(0), height: px(4), ..default() },
        BackgroundColor(Color::srgba(1.0, 0.85, 0.4, 0.9)),
        Visibility::Hidden,
    ));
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
    // Health bar, above the status text (none for the living world's observer).
    if living_ui::enabled() {
        commands.spawn((HudText, Text::new(""), TextFont { font_size: bevy::text::FontSize::Px(15.0), ..default() }, Node { position_type: PositionType::Absolute, left: px(12), bottom: px(10), ..default() }));
        return;
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(12),
                bottom: px(96),
                width: px(220),
                height: px(12),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.6)),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        ))
        .with_children(|bar| {
            bar.spawn((HealthFill, Node { width: percent(100), height: percent(100), ..default() }, BackgroundColor(Color::srgb(0.85, 0.2, 0.2))));
        });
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

/// The red part of the health bar.
#[derive(Component)]
struct HealthFill;

/// Crosshair ring; the hand dot moves inside it.
#[derive(Component)]
struct Ring;
#[derive(Component)]
struct HandDot;
/// Bow draw meter under the crosshair.
#[derive(Component)]
struct ChargeBar;

const RING_R: f32 = 16.0;
/// The camera's vertical field of view (degrees).
const FOV: f32 = 75.0;
const DOT_R: f32 = 4.0;

fn place_crosshair(
    mut combat: ResMut<facet::combat::Combat>,
    windows: Query<&Window>,
    mut ring: Query<(&mut Node, &mut Visibility, &mut BorderColor), (With<Ring>, Without<HandDot>, Without<ChargeBar>)>,
    mut dot: Query<(&mut Node, &mut Visibility, &mut BackgroundColor), (With<HandDot>, Without<ChargeBar>)>,
    mut bar: Query<(&mut Node, &mut Visibility), With<ChargeBar>>,
) {
    use facet::combat::{BowPhase, StabPhase, SwingPhase, WeaponKind};
    let Ok(window) = windows.single() else { return };
    let center = Vec2::new(window.width(), window.height()) * 0.5;
    let shown = if combat.enabled { Visibility::Inherited } else { Visibility::Hidden };
    // Meters â†’ pixels, so the idle dot stays inside the ring.
    let scale = (RING_R - DOT_R) / facet::combat::HAND_MAX_RADIUS;
    // The slash flies out through the dot: match its aim ray to where the
    // dot is drawn (pixels per m of hand offset over the focal length).
    let focal = window.height() * 0.5 / (FOV.to_radians() * 0.5).tan();
    combat.dot_scale = scale / focal;
    if let Ok((mut node, mut vis, mut color)) = ring.single_mut() {
        *vis = shown;
        node.left = px(center.x - RING_R);
        node.top = px(center.y - RING_R);
        *color = BorderColor::all(if combat.technique_ready() {
            Color::srgb(0.3, 1.0, 0.4)
        } else if combat.fist_hook_ready() {
            // Let go now for a hook / backhand.
            Color::srgb(1.0, 0.6, 0.2)
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.5)
        });
    }
    if let Ok((mut node, mut vis, mut color)) = dot.single_mut() {
        *vis = shown;
        let p = center + Vec2::new(combat.hand_offset.x, -combat.hand_offset.y) * scale - Vec2::splat(DOT_R);
        node.left = px(p.x);
        node.top = px(p.y);
        color.0 = match combat.weapon {
            WeaponKind::Sword => match combat.swing {
                SwingPhase::Idle => Color::srgba(1.0, 1.0, 1.0, 0.9),
                SwingPhase::Active => Color::srgb(1.0, 0.3, 0.2),
                SwingPhase::ParryRecovery => Color::srgb(1.0, 0.8, 0.2),
            },
            WeaponKind::Spear => match combat.stab {
                StabPhase::Idle => Color::srgba(1.0, 1.0, 1.0, 0.9),
                StabPhase::Charging => Color::srgb(1.0, 0.6, 0.2),
                _ => Color::srgb(1.0, 0.3, 0.2),
            },
            WeaponKind::Bow => Color::srgba(1.0, 1.0, 1.0, 0.9),
            WeaponKind::Fists if combat.fist_charging() => Color::srgb(1.0, 0.6, 0.2),
            WeaponKind::Fists if combat.engaged() => Color::srgb(1.0, 0.3, 0.2),
            WeaponKind::Fists => Color::srgba(1.0, 1.0, 1.0, 0.9),
        };
    }
    if let Ok((mut node, mut vis)) = bar.single_mut() {
        let drawing = combat.enabled && combat.weapon == WeaponKind::Bow && combat.bow == BowPhase::Drawing;
        *vis = if drawing { Visibility::Inherited } else { Visibility::Hidden };
        node.width = px(40.0 * combat.charge);
        node.left = px(center.x - 20.0);
        node.top = px(center.y + RING_R + 8.0);
    }
}

/// Whatever is in hand: a weapon (or bare fists) to fight with, or a
/// material to build with.
fn hold_item(players: Query<&Inventory, With<FirstPerson>>, mut combat: ResMut<facet::combat::Combat>, mut tool: ResMut<Tool>, mut was: Local<Option<Option<Item>>>) {
    let Ok(inv) = players.single() else { return };
    let held = inv.held();
    if *was == Some(held) {
        return;
    }
    *was = Some(held);
    match held.and_then(Item::builds) {
        // The Core in hand: no weapon (RMB seats it).
        None if held == Some(Item::Core) => combat.enabled = false,
        Some(m) => {
            combat.enabled = false;
            tool.material = m;
        }
        None => {
            combat.enabled = true;
            let (w, grade) = (inv.weapon(), inv.grade());
            if combat.weapon != w || combat.grade != grade {
                combat.grade = grade;
                combat.equip(w);
            }
        }
    }
}

/// Wheel: block size (with a material in hand).
fn tool_input(scroll: Res<AccumulatedMouseScroll>, combat: Res<facet::combat::Combat>, mut tool: ResMut<Tool>) {
    if !combat.enabled && scroll.delta.y != 0.0 {
        tool.size = (tool.size * 1.15f32.powf(scroll.delta.y.signum())).clamp(0.5, 10.0);
    }
}

/// Swing direction for strike number `n`, in the camera's screen plane:
/// sword swings alternate diagonals; claws rake steeply downward.
fn swing_dir(kind: SlashKind, n: u32, cam: &GlobalTransform) -> Vec3 {
    let side = if n.is_multiple_of(2) { 1.0 } else { -1.0 };
    let angle: f32 = match kind {
        SlashKind::Sword => 30f32.to_radians() * side,
        SlashKind::Claws { .. } => 70f32.to_radians() + 10f32.to_radians() * side,
    };
    *cam.right() * angle.cos() + *cam.up() * angle.sin()
}

/// The mark a strike leaves where it hits; `size` is the tool size.
fn slash_at(kind: SlashKind, hit: &RayHit, swing: Vec3, size: f32) -> Shape {
    Shape::Slash(Slash::new(kind, hit.point, hit.normal, swing, size / 1.5))
}

/// Q / E: strike whatever solid surface is under the crosshair.
fn strike(
    keys: Res<ButtonInput<KeyCode>>,
    cursors: Query<&CursorOptions>,
    mut terrain: ResMut<Terrain>,
    mut tool: ResMut<Tool>,
    players: Query<(&FirstPerson, &Children)>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
) {
    let kind = if keys.just_pressed(KeyCode::KeyQ) {
        SlashKind::Sword
    } else if keys.just_pressed(KeyCode::KeyE) {
        SlashKind::Claws { count: 3 }
    } else {
        return;
    };
    if !cursor_locked(&cursors) {
        return;
    }
    let Some((fp, children)) = players.iter().next() else { return };
    let Some(cam) = children.iter().find_map(|c| cams.get(c).ok()) else { return };
    let Some(hit) = terrain.raycast(cam.translation(), fp.look_dir(), REACH) else { return };
    tool.swings += 1;
    let mark = slash_at(kind, &hit, swing_dir(kind, tool.swings, cam), tool.size);
    terrain.sculpt(mark, Brush::Remove);
}

/// What a block of edge `size` costs: about how many samples it fills
/// (16 for a 1 m block of anything).
fn block_cost(size: f32, voxel: f32) -> u32 {
    fill_cost(((size / voxel).powi(3)).round() as usize)
}

/// What filling this many samples uses up.
fn fill_cost(samples: usize) -> u32 {
    (samples as f32 * mat::BUILT).ceil() as u32
}

/// With a material in hand, RMB builds a block of it, using up as much as
/// it fills.
#[allow(clippy::too_many_arguments)]
fn sculpt(
    combat: Res<facet::combat::Combat>,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursors: Query<&CursorOptions>,
    mut terrain: ResMut<Terrain>,
    mut tool: ResMut<Tool>,
    mut players: Query<(&FirstPerson, &Transform, &Children, &mut Inventory)>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    cores: Query<(&facet::dungeon::Core, &Transform), Without<FirstPerson>>,
    mut gizmos: Gizmos,
    mut was_locked: Local<bool>,
) {
    let dt = time.delta_secs();
    tool.cooldown -= dt;
    tool.build_held = if mouse.pressed(MouseButton::Right) { tool.build_held + dt } else { 0.0 };
    // The click that captures the mouse shouldn't also build.
    let locked = cursor_locked(&cursors);
    let fresh = locked && !*was_locked;
    *was_locked = locked;
    if !locked || fresh || combat.enabled {
        return;
    }
    let Some((fp, body, children, mut inv)) = players.iter_mut().next() else { return };
    // (Not while the Core is looking on.)
    if fp.idle {
        return;
    }
    let Some(item) = inv.held().filter(|i| i.builds().is_some()) else { return };
    let Some(cam) = children.iter().find_map(|c| cams.get(c).ok()) else { return };
    let Some(hit) = terrain.raycast(cam.translation(), fp.look_dir(), REACH) else { return };

    // An upright cube resting on the face you point at (sunk in a little
    // so it fuses), one flat face turned toward you.
    let shape = place_block(&hit, tool.size, cam.translation());
    // Never build into the player (you'd end up inside the rock), or with
    // too little of the material.
    let t = &fp.tuning;
    let feet = body.translation;
    let blocked = shape.overlaps_capsule(feet + Vec3::Y * t.radius, feet + Vec3::Y * (t.height - t.radius), t.radius + 0.05);
    let short = inv.count(item) < block_cost(tool.size, terrain.voxel_size());
    // Never right up against the Core (walls round it are fine).
    let blocked = blocked || cores.iter().any(|(core, ctf)| facet::dungeon::crowds(core, ctf.translation, &shape));
    if let Shape::Box { center, half, rotation } = shape {
        let color = if blocked || short { Color::srgb(1.0, 0.25, 0.2) } else { Color::srgba(1.0, 1.0, 1.0, 0.7) };
        gizmos.cube(Transform { translation: center, rotation, scale: half * 2.0 }, color);
    }
    if blocked || short || !mouse.pressed(MouseButton::Right) {
        return;
    }
    // A click places exactly one block; holding repeats only after a delay.
    let click = mouse.just_pressed(MouseButton::Right);
    if !(click || tool.build_held >= BUILD_HOLD_DELAY) || tool.cooldown > 0.0 {
        return;
    }
    tool.placed += 1;
    if terrain.sculpt(shape, build_brush(tool.material, tool.placed)) {
        tool.cooldown = BUILD_INTERVAL;
        let used = fill_cost(terrain.filled).min(inv.count(item));
        inv.take(item, used);
    }
}

fn update_hud(
    time: Res<Time<Real>>,
    tool: Res<Tool>,
    terrain: Res<Terrain>,
    players: Query<(&FirstPerson, &Transform, Option<&Stats>, Option<&Health>, Option<&Inventory>)>,
    mut text: Query<&mut Text, With<HudText>>,
    mut fill: Query<(&mut Node, &mut BackgroundColor), With<HealthFill>>,
) {
    let Some((fp, tf, stats, health, inv)) = players.iter().next() else { return };
    let mut vitals = String::new();
    if let (Some(s), Some(h)) = (stats, health) {
        vitals = format!(
            "HP {:.0}/{:.0}\nSTR {}  DEX {}  VIT {}  END {}  INT {}  WIS {}\n",
            h.current, h.max, s.strength, s.dexterity, s.vitality, s.endurance, s.intelligence, s.wisdom
        );
        if let Ok((mut node, mut color)) = fill.single_mut() {
            node.width = percent(h.fraction() * 100.0);
            // Flashes white when hit.
            color.0 = Color::srgb(0.85, 0.2, 0.2).mix(&Color::WHITE, h.hurt * 0.8);
        }
    }
    let Ok(mut text) = text.single_mut() else { return };
    let p = tf.translation;
    let hand = match inv.and_then(Inventory::held) {
        Some(item) if item.builds().is_some() => {
            format!("{}: RMB place a {:.1}m block ({} each, wheel: size)", item.name(), tool.size, block_cost(tool.size, terrain.voxel_size()))
        }
        Some(item) => item.name().to_string(),
        None => "fists".to_string(),
    };
    **text = vitals
        + &format!(
        "{:.0} fps   pos {:.0} {:.0} {:.0}   chunks {} colliding {}{}
{}   (1-{}: hotbar, Tab: inventory)",
        1.0 / time.delta_secs().max(1e-4),
        p.x,
        p.y,
        p.z,
        terrain.chunks.len(),
        terrain.colliders.len(),
        if fp.flying { "   FLY" } else { "" },
        hand,
        HOTBAR,
    );
    // The observer has no body or hands: keep only the fps and position line.
    if living_ui::enabled() {
        let line = text.lines().find(|l| l.contains(" fps")).unwrap_or_default().to_string();
        **text = line;
    }
}

