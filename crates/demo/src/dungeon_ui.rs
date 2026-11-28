//! The Core in the demo: seating and picking it up, its health and
//! Essence on screen, and what happens when it shatters.
//!
//! - Core in hand: a sphere previews its Domain where you aim; RMB seats it.
//! - R (near a seated Core, looking at it): pick it up again.
//! - G: grow a slime mob at the seated Core (once slimes are imprinted;
//!   costs Essence). Fallen mobs grow back on their own.
//! - C: become the Core (with it seated): the camera flies free inside the
//!   Domain (WASD / Space / Ctrl, Shift faster) while the Avatar stands
//!   idle; C again to go back. `--oversee` starts there (with `--seat`).
//!   There each mob's respawn point shows as a white outline of it
//!   (through walls), and the Core has its own hotbar (1-5): LMB on a point
//!   picks it up into the Core (the mob lives on, but won't regrow while
//!   it's held), RMB sets a held point of the selected kind down where you
//!   look, inside the Domain: its mob guards there and regrows there.
//! - The horde (`facet::waves`) starts once the Core is first seated: the
//!   run's clock, the horde's size and the next special wave show top left.
//!   `--time S` starts the clock S seconds in (to try a later stage).
//! - N: call a raid (three heroes come for the Core). Kill a thief and the
//!   Core drops loose: R to take it back.
//! - Top left: the Core's health and state, Essence by species, its mobs,
//!   the raid, and notices as deaths are absorbed.
//! - `--seat [D]`: start with the Core already seated D (5) meters ahead;
//!   with `--brood N`, slimes imprinted and N mob slimes grown; with
//!   `--raid [N]`, N (3) heroes on their way.

use bevy::prelude::*;
use bevy::window::CursorOptions;
use facet::dungeon::{self, Absorbed, Brood, Core, CoreShattered, Essence, Overseer, Species};
use facet::inventory::{HOTBAR, Inventory, Item};
use facet::player::cursor_locked;
use facet::raid::{CallRaid, RaidNews, Raider};
use facet::waves::{Horde, WaveNews, Waves};
use facet::stats::Health;
use facet::{FirstPerson, FirstPersonCamera, Terrain, TerrainSet};

/// How far away you can seat the Core (m), and pick it up.
const SEAT_REACH: f32 = 8.0;
const PICK_REACH: f32 = 4.0;
/// Seconds a notice stays up.
const NOTICE_TIME: f32 = 4.0;

pub struct DungeonUiPlugin;

impl Plugin for DungeonUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Notices>()
            .init_resource::<CoreHand>()
            .init_gizmo_group::<Outlines>()
            .add_systems(Startup, (spawn_core_hud, spawn_core_bar, outlines_on_top))
            .add_systems(Update, (overseer_hands, show_core_bar).chain().after(oversee_input))
            .add_systems(PostStartup, spawn_spike_post)
            .add_systems(Update, (spawn_zoo, pummel))
            .add_systems(Last, bench_horde.run_if(|| arg_f32("--bench-horde").is_some()))
            .add_systems(Update, (seat_at_start, core_input, oversee_input, shatter, notices, core_hud).chain().after(TerrainSet));
    }
}

#[derive(Resource, Default)]
struct Notices {
    lines: Vec<(String, f32)>,
    /// A big centered message (the Core shattered) and its time left.
    banner: Option<(String, f32)>,
}

#[derive(Component)]
struct CoreText;
#[derive(Component)]
struct CoreFill;
#[derive(Component)]
struct Banner;

fn spawn_core_hud(mut commands: Commands) {
    let panel = commands
        .spawn(Node { position_type: PositionType::Absolute, left: px(12), top: px(10), flex_direction: FlexDirection::Column, row_gap: px(4), ..default() })
        .id();
    let bar = commands
        .spawn((
            Node { width: px(220), height: px(10), border: UiRect::all(px(1.5)), ..default() },
            BorderColor::all(Color::srgba(0.8, 0.95, 1.0, 0.7)),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
        ))
        .with_children(|b| {
            b.spawn((CoreFill, Node { width: percent(100), height: percent(100), ..default() }, BackgroundColor(Color::srgb(0.55, 0.85, 1.0))));
        })
        .id();
    let text = commands.spawn((CoreText, Text::new(""), TextFont { font_size: bevy::text::FontSize::Px(15.0), ..default() }, TextColor(Color::srgb(0.88, 0.96, 1.0)))).id();
    commands.entity(panel).add_children(&[bar, text]);
    commands.spawn((
        Banner,
        Text::new(""),
        TextFont { font_size: bevy::text::FontSize::Px(30.0), ..default() },
        TextColor(Color::srgb(0.85, 0.95, 1.0)),
        TextLayout::justify(Justify::Center),
        Node { position_type: PositionType::Absolute, top: percent(30), width: percent(100), justify_content: JustifyContent::Center, ..default() },
    ));
}

/// --zoo: a wolf, a bat and a goblin ahead of the camera, standing for
/// their portraits (with --spike: the wolf and bat hunt the post instead).
fn spawn_zoo(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    beasts: Res<facet::beast::BeastAssets>,
    humans: Res<facet::human::HumanAssets>,
    terrain: Res<Terrain>,
    players: Query<&FirstPerson>,
    mut done: Local<bool>,
) {
    let goblins = std::env::args().any(|a| a == "--goblins");
    if *done || !(std::env::args().any(|a| a == "--zoo") || goblins) || !players.iter().any(|p| p.placed) {
        return;
    }
    let (x0, z0) = (arg_f32("--x").unwrap_or(0.0), arg_f32("--z").unwrap_or(0.0));
    let ground = |x: f32, z: f32| terrain.raycast(Vec3::new(x, 120.0, z), Vec3::NEG_Y, 300.0).map(|h| h.point);
    // --goblins: three goblins in a row facing the camera, and a human for
    // scale (all standing still).
    if goblins {
        let spots: Vec<_> = [-1.2f32, 0.0, 1.2, 2.5].iter().filter_map(|&x| ground(x0 + x, z0 - 6.0)).collect();
        if spots.len() < 4 {
            return;
        }
        *done = true;
        for (k, &at) in spots.iter().enumerate() {
            let e = if k < 3 {
                facet::goblin::spawn_goblin(&mut commands, &mut meshes, &humans, &beasts.material, at, 11 + k as u32 * 7, true)
            } else {
                let look = facet::human::HumanLook::random(&mut facet::lowpoly::Rng(5)).with_headgear(facet::human::Headgear::KnightHelm);
                facet::human::spawn_human(&mut commands, &mut meshes, &humans, at, look, 0.0, 3)
            };
            commands.queue(move |world: &mut World| {
                if let Some(mut c) = world.get_mut::<facet::creature::Creature>(e) {
                    c.home = at;
                    c.pause = 1e9;
                    c.yaw = std::f32::consts::PI;
                }
            });
        }
        return;
    }
    let (Some(w), Some(b), Some(g)) = (ground(x0 - 0.9, z0 - 3.2), ground(x0 + 1.1, z0 - 3.0), ground(x0 + 0.1, z0 - 4.6)) else { return };
    *done = true;
    let hunting = std::env::args().any(|a| a == "--spike");
    let wolf = facet::beast::spawn_wolf(&mut commands, &mut meshes, &beasts, w, 1.0, 3, false);
    let bat = facet::beast::spawn_bat(&mut commands, &mut meshes, &beasts, b + Vec3::Y * 1.3, 1.4, 5, false);
    // The goblin as one of the Core's (it stands still, facing the camera).
    let goblin = facet::goblin::spawn_goblin(&mut commands, &mut meshes, &humans, &beasts.material, g, 7, !hunting);
    commands.queue(move |world: &mut World| {
        for e in [wolf, bat] {
            if let Some(mut beast) = world.get_mut::<facet::beast::Beast>(e) {
                if !hunting {
                    beast.aggro = 0.0;
                }
            }
        }
        if let Some(mut c) = world.get_mut::<facet::creature::Creature>(wolf) {
            if !hunting {
                c.pause = 1e9;
                // Side-on to the camera.
                c.yaw = -std::f32::consts::FRAC_PI_2;
            }
        }
        if let Some(mut c) = world.get_mut::<facet::creature::Creature>(goblin) {
            if !hunting {
                c.home = g;
                c.yaw = std::f32::consts::PI;
            }
        }
    });
}

/// --pummel: once a second, every creature takes a light blow from the
/// camera's left (side-on, to watch how they react to being hit).
fn pummel(
    time: Res<Time>,
    mut every: Local<f32>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    targets: Query<(Entity, &GlobalTransform, &facet::combat::Hittable), (With<Health>, Without<Core>)>,
    mut hits: MessageWriter<facet::combat::CombatHit>,
) {
    if !std::env::args().any(|a| a == "--pummel") {
        return;
    }
    *every += time.delta_secs();
    if *every < 1.0 {
        return;
    }
    *every = 0.0;
    let Ok(cam) = cams.single() else { return };
    let _ = cam.translation();
    for (e, tf, h) in &targets {
        let point = h.center(tf.translation());
        let from = point + *cam.left() * 2.0;
        let dir = (point - from).normalize_or_zero();
        hits.write(facet::combat::CombatHit { target: e, dir, point, from, damage: 6.0, crit: false, technique: false, by: None });
    }
}

/// --spike (with --duel): a training post beside the duel slime, on the
/// Core's side, so the slime shakes and spikes at it side-on to the camera.
fn spawn_spike_post(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, humans: Res<facet::human::HumanAssets>, mut players: Query<&mut FirstPerson>) {
    if !std::env::args().any(|a| a == "--spike") {
        return;
    }
    // (Flying: the slime leaves you be and goes for the post.)
    for mut fp in &mut players {
        fp.flying = true;
    }
    let (x0, z0) = (arg_f32("--x").unwrap_or(0.0), arg_f32("--z").unwrap_or(0.0));
    let mut b = facet::lowpoly::MeshBuilder::new();
    let wood = Color::srgb(0.5, 0.36, 0.22);
    b.prism(Vec3::ZERO, Vec3::Y * 1.55, 0.09, 0.08, 7, 1.0, wood);
    b.blob(Vec3::Y * 1.6, Vec3::new(0.11, 0.13, 0.11), 0.06, 3, Color::srgb(0.78, 0.68, 0.45), |_| true);
    let at = Vec3::new(x0 + 1.9, 60.0, z0 - 2.4);
    let mut post = facet::creature::Creature::new(at.with_y(0.0), 0.0, 0.0, 99);
    post.pause = 1e9;
    commands.spawn((
        Mesh3d(meshes.add(b.build())),
        MeshMaterial3d(humans.material.clone()),
        Transform::from_translation(at),
        Visibility::Hidden,
        post,
        facet::combat::Hittable { radius: 0.2, height: 1.7 },
        Health::full(1e6),
        dungeon::Mob { species: Species::Slime },
    ));
}

/// --bench-horde SECS (with --seat, and --time to pick the stage): let the
/// horde fill up for 20 s, then time SECS of frames and print the stats and
/// the costliest profile scopes.
fn bench_horde(time: Res<Time>, waves: Res<Waves>, horde: Query<(), With<Horde>>, mut frames: Local<Vec<f32>>, mut counts: Local<Vec<usize>>, mut exit: MessageWriter<AppExit>, mut started: Local<Option<f32>>) {
    let secs = arg_f32("--bench-horde").unwrap_or(10.0);
    if !waves.running {
        return;
    }
    let start = *started.get_or_insert(waves.time);
    let t = waves.time - start;
    if t < 20.0 {
        return;
    }
    if frames.is_empty() {
        facet::profile::enable();
    }
    facet::profile::end_frame();
    frames.push(time.delta_secs() * 1e3);
    counts.push(horde.iter().count());
    if t < 20.0 + secs {
        return;
    }
    let mut v = frames.clone();
    v.sort_by(|a, b| a.total_cmp(b));
    let avg = v.iter().sum::<f32>() / v.len() as f32;
    let horde = counts.iter().sum::<usize>() as f32 / counts.len() as f32;
    println!(
        "HORDE BENCH {} frames, ~{horde:.0} horde slimes: avg {avg:.2} ms ({:.0} fps), p50 {:.2}, p99 {:.2}, worst {:.2}, >25 ms: {}",
        v.len(),
        1e3 / avg,
        v[v.len() / 2],
        v[v.len() * 99 / 100],
        v[v.len() - 1],
        v.iter().filter(|&&f| f > 25.0).count()
    );
    print!("{}", facet::profile::report(v.len()));
    exit.write(AppExit::Success);
}

fn arg_f32(name: &str) -> Option<f32> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

/// --seat: the Core starts seated a few meters ahead of the spawn.
fn seat_at_start(
    mut done: Local<bool>,
    terrain: Res<Terrain>,
    mut players: Query<(&FirstPerson, &Transform, &mut Inventory)>,
    mut cores: Query<(&mut Core, &mut Transform), Without<FirstPerson>>,
    mut essence: ResMut<Essence>,
    mut brood: ResMut<Brood>,
    mut raids: MessageWriter<CallRaid>,
) {
    if *done || !std::env::args().any(|a| a == "--seat") {
        return;
    }
    let (Ok((fp, body, mut inv)), Ok((mut core, mut tf))) = (players.single_mut(), cores.single_mut()) else { return };
    let ahead = body.translation + fp.look_dir().with_y(0.0).normalize_or(Vec3::NEG_Z) * arg_f32("--seat").unwrap_or(5.0);
    let Some(hit) = terrain.raycast(ahead.with_y(100.0), Vec3::NEG_Y, 200.0) else { return };
    inv.take(Item::Core, 1);
    dungeon::seat(&mut core, &mut tf, hit.point);
    *done = true;
    // --brood N: slimes imprinted, with the Essence for N, grown.
    if let Some(n) = arg_f32("--brood") {
        let s = Species::Slime;
        for _ in 0..s.imprint_after() {
            essence.absorb(s, s.cost() * n / s.imprint_after() as f32);
        }
        for _ in 0..n as usize {
            dungeon::grow(s, &core, &mut essence, &mut brood);
        }
    }
    if std::env::args().any(|a| a == "--raid") {
        raids.write(CallRaid { heroes: arg_f32("--raid").map_or(3, |n| n as usize) });
    }
}

/// Core in hand: RMB seats it where you aim. R near a seated Core picks
/// it up into the hand.
#[allow(clippy::too_many_arguments)]
fn core_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursors: Query<&CursorOptions>,
    terrain: Res<Terrain>,
    mut players: Query<(&FirstPerson, &Children, &mut Inventory)>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    mut cores: Query<(&mut Core, &mut Transform)>,
    mut notices: ResMut<Notices>,
    mut essence: ResMut<Essence>,
    mut brood: ResMut<Brood>,
    mut raids: MessageWriter<CallRaid>,
    mut gizmos: Gizmos,
    mut was_locked: Local<bool>,
) {
    // The click that captures the mouse shouldn't also seat it.
    let locked = cursor_locked(&cursors);
    let fresh = locked && !*was_locked;
    *was_locked = locked;
    if !locked || fresh {
        return;
    }
    let (Ok((fp, children, mut inv)), Ok((mut core, mut tf))) = (players.single_mut(), cores.single_mut()) else { return };
    let Some(eye) = children.iter().find_map(|c| cams.get(c).ok()).map(|c| c.translation()) else { return };
    let look = fp.look_dir();
    if keys.just_pressed(KeyCode::KeyN) {
        raids.write(CallRaid { heroes: 3 });
    }
    if keys.just_pressed(KeyCode::KeyG) {
        let s = Species::Slime;
        let l = essence.of(s);
        let why = if !l.imprinted(s) {
            Some(format!("The Core doesn't know slimes yet: absorb {} more.", s.imprint_after() - l.absorbed))
        } else if !core.seated {
            Some("Seat the Core to grow mobs.".to_string())
        } else if l.essence < s.cost() {
            Some(format!("Not enough slime essence ({:.0}/{:.0}).", l.essence, s.cost()))
        } else {
            None
        };
        match why {
            Some(why) => notices.lines.push((why, NOTICE_TIME)),
            None => {
                dungeon::grow(s, &core, &mut essence, &mut brood);
                notices.lines.push(("A slime wells up from the Core.".into(), NOTICE_TIME));
            }
        }
    }
    if inv.held() == Some(Item::Core) && !core.seated {
        let Some(hit) = terrain.raycast(eye, look, SEAT_REACH) else { return };
        // Where it would hover, and the Domain it would grow.
        let at = hit.point + Vec3::Y * dungeon::HOVER;
        gizmos.sphere(Isometry3d::from_translation(at), 0.3, Color::srgb(0.6, 0.9, 1.0));
        gizmos.sphere(Isometry3d::from_translation(at), core.radius, Color::srgba(1.0, 1.0, 1.0, 0.25));
        if mouse.just_pressed(MouseButton::Right) {
            inv.take(Item::Core, 1);
            dungeon::seat(&mut core, &mut tf, hit.point);
            notices.lines.push(("The Core takes root.".into(), NOTICE_TIME));
        }
    } else if (core.seated || core.loose) && keys.just_pressed(KeyCode::KeyR) {
        // Looking at it, close enough.
        let to = tf.translation - eye;
        let off_ray = (to - look * to.dot(look)).length();
        if to.length() <= PICK_REACH && to.dot(look) > 0.0 && off_ray < 0.8 {
            dungeon::pick_up(&mut core);
            inv.add(Item::Core, 1);
            let slot = if inv.held().is_none() { inv.selected } else { (0..HOTBAR).find(|&s| inv.hotbar[s].is_none()).unwrap_or(inv.selected) };
            inv.assign(slot, Some(Item::Core));
            notices.lines.push(("The Core's roots pull up: it withers while you carry it.".into(), NOTICE_TIME));
        }
    }
}

/// C: switch between the Avatar and the Core's overseer view (--oversee:
/// start in it once the Core is seated).
fn oversee_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut overseer: ResMut<Overseer>,
    cores: Query<(&Core, &Transform), Without<FirstPerson>>,
    mut players: Query<(&mut FirstPerson, &Transform)>,
    mut notices: ResMut<Notices>,
    mut started: Local<bool>,
) {
    let (Ok((core, ctf)), Ok((mut fp, body))) = (cores.single(), players.single_mut()) else { return };
    let auto = !*started && core.seated && core.bloom >= 1.0 && std::env::args().any(|a| a == "--oversee");
    if !keys.just_pressed(KeyCode::KeyC) && !auto {
        return;
    }
    *started = true;
    let on = !overseer.active;
    if !dungeon::oversee(on, &mut overseer, core, ctf.translation, &mut fp, body.translation) && on {
        notices.lines.push(("Seat the Core to watch over its Domain.".into(), NOTICE_TIME));
    }
}

/// Outlines of the Core's creatures, seen through walls.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct Outlines;

fn outlines_on_top(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<Outlines>();
    config.depth_bias = -1.0;
    config.line.width = 2.5;
}

/// The Core's own hotbar: which kind of creature is in its hand.
#[derive(Resource, Default)]
struct CoreHand {
    selected: usize,
}

#[derive(Component)]
struct CoreBar;
#[derive(Component)]
struct CoreSlot(usize);

/// The Core's hotbar: bottom center, in place of the Avatar's while it
/// looks on. One slot per kind of creature.
fn spawn_core_bar(mut commands: Commands) {
    const SLOT: f32 = 76.0;
    commands
        .spawn((
            CoreBar,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(12),
                left: percent(50),
                margin: UiRect::left(px(-(SLOT + 6.0) * Species::ALL.len() as f32 * 0.5)),
                column_gap: px(6),
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|bar| {
            for i in 0..Species::ALL.len() {
                bar.spawn((
                    CoreSlot(i),
                    Text::new(""),
                    TextFont { font_size: bevy::text::FontSize::Px(13.0), ..default() },
                    TextColor(Color::srgb(0.88, 0.96, 1.0)),
                    Node { width: px(SLOT), height: px(SLOT), border: UiRect::all(px(2)), padding: UiRect::all(px(4)), ..default() },
                    BorderColor::all(Color::srgba(0.8, 0.95, 1.0, 0.35)),
                    BackgroundColor(Color::srgba(0.0, 0.05, 0.1, 0.5)),
                ));
            }
        });
}

/// The Core's hotbar: shown while it looks on; each slot a kind of
/// creature, how many of its respawn points the Core holds and how many of
/// it are out.
fn show_core_bar(
    overseer: Res<Overseer>,
    hand: Res<CoreHand>,
    brood: Res<Brood>,
    mut bar: Query<&mut Visibility, With<CoreBar>>,
    mut slots: Query<(&CoreSlot, &mut Text, &mut BorderColor)>,
) {
    if let Ok(mut v) = bar.single_mut() {
        *v = if overseer.active { Visibility::Inherited } else { Visibility::Hidden };
    }
    for (slot, mut text, mut border) in &mut slots {
        **text = match Species::ALL.get(slot.0) {
            Some(&s) => {
                let (alive, _) = brood.count(s);
                format!("{}\n{}\n{} held\n{} out", slot.0 + 1, s.name(), brood.stored(s), alive)
            }
            None => format!("{}", slot.0 + 1),
        };
        *border = BorderColor::all(if slot.0 == hand.selected { Color::srgb(0.6, 0.9, 1.0) } else { Color::srgba(0.8, 0.95, 1.0, 0.35) });
    }
}

/// While the Core looks on: outline each mob's respawn point (and a thread
/// to the mob, if it's alive); LMB picks the point in the crosshair up into
/// the Core, RMB sets a held point of the selected kind down where you look
/// (inside the Domain); 1-4 pick the kind.
#[allow(clippy::too_many_arguments)]
fn overseer_hands(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursors: Query<&CursorOptions>,
    overseer: Res<Overseer>,
    terrain: Res<Terrain>,
    mut hand: ResMut<CoreHand>,
    mut brood: ResMut<Brood>,
    cores: Query<(&Core, &Transform), Without<FirstPerson>>,
    mobs: Query<&GlobalTransform, With<dungeon::Mob>>,
    mut notices: ResMut<Notices>,
    mut outlines: Gizmos<Outlines>,
) {
    if !overseer.active {
        return;
    }
    let Ok((core, ctf)) = cores.single() else { return };
    for (i, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5].into_iter().enumerate() {
        if keys.just_pressed(key) {
            hand.selected = i;
        }
    }
    let eye = overseer.at;
    let look = Quat::from_euler(EulerRot::YXZ, overseer.yaw, overseer.pitch, 0.0) * Vec3::NEG_Z;
    // The size a mob of the kind stands, to outline at its point.
    // (radius, how high its middle is): a bat hangs in the air over its point.
    let body = |s: Species| match s {
        Species::Slime => (0.42 * dungeon::MOB_SLIME_SIZE, 0.3 * dungeon::MOB_SLIME_SIZE),
        Species::Wolf => (0.42, 0.6),
        Species::Bat => (0.35, 1.8),
        Species::Goblin => (0.25, 0.5),
        Species::Human => (0.3, 0.9),
    };
    // The point in the crosshair: nearest along the look that it passes close to.
    let hovered = brood
        .places
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.stored)
        .filter_map(|(i, p)| {
            let (r, h) = body(p.species);
            let center = p.post? + Vec3::Y * h;
            let along = (center - eye).dot(look);
            let off = (center - eye - look * along).length();
            (along > 0.0 && along < 60.0 && off < r + 0.35).then_some((i, along))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);
    // Every point, as a white outline of its creature (the one in the
    // crosshair brighter), with a thread to the mob if it's alive.
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (i, place) in brood.places.iter().enumerate() {
        let (Some(post), false) = (place.post, place.stored) else { continue };
        let lit = Some(i) == hovered;
        let color = if lit { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.6) };
        let (r, h) = body(place.species);
        outlines.sphere(Isometry3d::from_translation(post + Vec3::Y * h), r, color);
        outlines.circle(Isometry3d::new(post + Vec3::Y * 0.05, flat), r * 1.25, color);
        if let Some(at) = place.mob.and_then(|m| mobs.get(m).ok()) {
            outlines.line(post + Vec3::Y * h, at.translation() + Vec3::Y * h, color.with_alpha(0.25));
        }
    }
    let locked = cursor_locked(&cursors);
    if locked && mouse.just_pressed(MouseButton::Left) {
        if let Some(i) = hovered.filter(|&i| dungeon::stash(&mut brood, i)) {
            let place = brood.places[i];
            let fate = if place.mob.is_some() { "it lives on, but won't regrow until you set the point down" } else { "it won't regrow until you set the point down" };
            notices.lines.push((format!("{} respawn point picked up: {fate}.", place.species.name()), NOTICE_TIME * 1.5));
        }
    }
    // Where the selected kind would go.
    let Some(&species) = Species::ALL.get(hand.selected) else { return };
    if brood.stored(species) == 0 {
        return;
    }
    let Some(hit) = terrain.raycast(eye, look, 60.0) else { return };
    let inside = core.holds(ctf.translation, hit.point);
    let color = if inside { Color::srgb(0.6, 0.9, 1.0) } else { Color::srgb(1.0, 0.3, 0.25) };
    outlines.circle(Isometry3d::new(hit.point + Vec3::Y * 0.05, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), 0.5, color);
    if locked && mouse.just_pressed(MouseButton::Right) {
        if !inside {
            notices.lines.push(("Only inside the Domain.".into(), NOTICE_TIME));
        } else if dungeon::post(&mut brood, species, hit.point) {
            notices.lines.push((format!("{} respawn point set down: it waits (and regrows) there.", species.name()), NOTICE_TIME));
        }
    }
}

/// The Core shattered: the run is over. For now a new Core forms in your
/// hands, and everything absorbed is lost.
fn shatter(
    mut shattered: MessageReader<CoreShattered>,
    mut cores: Query<(&mut Core, &mut Health)>,
    mut players: Query<&mut Inventory, With<FirstPerson>>,
    mut essence: ResMut<Essence>,
    mut brood: ResMut<Brood>,
    mut notices: ResMut<Notices>,
    mut commands: Commands,
) {
    if shattered.read().count() == 0 {
        return;
    }
    let (Ok((mut core, mut h)), Ok(mut inv)) = (cores.single_mut(), players.single_mut()) else { return };
    *h = Health::full(h.max);
    if core.seated {
        dungeon::pick_up(&mut core);
    }
    if inv.count(Item::Core) == 0 {
        inv.add(Item::Core, 1);
        let slot = (0..HOTBAR).find(|&s| inv.hotbar[s].is_none()).unwrap_or(HOTBAR - 1);
        inv.assign(slot, Some(Item::Core));
    }
    *essence = Essence::default();
    // Its mobs crumble with it.
    for place in brood.places.drain(..) {
        if let Some(e) = place.mob {
            commands.entity(e).despawn();
        }
    }
    notices.banner = Some(("The Core is lost.\nThe run is over: a new Core forms in your hands.".into(), 6.0));
}

/// Absorbed deaths, imprints and the raid, as notices.
fn notices(
    time: Res<Time>,
    mut absorbed: MessageReader<Absorbed>,
    mut raid: MessageReader<RaidNews>,
    mut waves: MessageReader<WaveNews>,
    mut clock: ResMut<Waves>,
    mut notices: ResMut<Notices>,
    mut skipped: Local<bool>,
) {
    // --time S: the run's clock starts S seconds in.
    if !*skipped && clock.running {
        *skipped = true;
        let skip = arg_f32("--time").unwrap_or(0.0);
        clock.time += skip;
        clock.specials = (clock.time / facet::waves::SPECIAL_EVERY) as u32;
    }
    for w in waves.read() {
        let text = match w.special {
            facet::waves::Special::Raid => continue,
            facet::waves::Special::Swarm => format!("A swarm! {} slimes pour in from one side.", w.count),
            facet::waves::Special::Giant => if w.count == 1 { "A giant slime comes for the Core.".to_string() } else { format!("{} giant slimes come for the Core.", w.count) },
            facet::waves::Special::Pack => format!("A wolf pack! {} wolves, led by a big one.", w.count),
            facet::waves::Special::Bats => format!("A cloud of {} bats!", w.count),
            facet::waves::Special::Goblins => format!("A goblin band! {} goblins come to smash the Core.", w.count),
            facet::waves::Special::Rats => format!("A rat nest! {} rats, led by a big one.", w.count),
            facet::waves::Special::Boars => format!("A boar herd! {} boars, led by a big one. Step aside when they charge.", w.count),
        };
        notices.banner = Some((text, 3.0));
    }
    for news in raid.read() {
        match news {
            RaidNews::Coming(n) => notices.banner = Some((format!("A raid! {n} heroes come for the Core."), 3.0)),
            RaidNews::Taken => notices.banner = Some(("The Core is taken!\nKill the thief before it gets away.".into(), 4.0)),
            RaidNews::Dropped => notices.banner = Some(("The thief fell: the Core lies loose.\nR to take it back.".into(), 4.0)),
            RaidNews::Escaped => {}
        }
    }
    for a in absorbed.read() {
        notices.lines.push((format!("+{:.0} {} essence", a.essence, a.species.name()), NOTICE_TIME));
        if a.imprinted {
            notices.lines.push((format!("{} imprinted: the Core knows its shape.", a.species.name()), NOTICE_TIME * 1.5));
        }
    }
    let dt = time.delta_secs();
    notices.lines.iter_mut().for_each(|(_, t)| *t -= dt);
    notices.lines.retain(|(_, t)| *t > 0.0);
    let n = notices.lines.len();
    if n > 6 {
        notices.lines.drain(..n - 6);
    }
    if let Some((_, t)) = &mut notices.banner {
        *t -= dt;
        if *t <= 0.0 {
            notices.banner = None;
        }
    }
}

fn core_hud(
    cores: Query<(&Core, &Health, &Transform)>,
    players: Query<(&Transform, &Inventory), With<FirstPerson>>,
    essence: Res<Essence>,
    brood: Res<Brood>,
    raiders: Query<(), With<Raider>>,
    horde: Query<(), With<Horde>>,
    waves: Res<Waves>,
    overseer: Res<Overseer>,
    notices: Res<Notices>,
    mut text: Query<&mut Text, (With<CoreText>, Without<Banner>)>,
    mut fill: Query<(&mut Node, &mut BackgroundColor), With<CoreFill>>,
    mut banner: Query<&mut Text, (With<Banner>, Without<CoreText>)>,
) {
    let (Ok((core, h, tf)), Ok((body, inv))) = (cores.single(), players.single()) else { return };
    if let Ok((mut node, mut color)) = fill.single_mut() {
        node.width = percent(h.fraction() * 100.0);
        // Pales as it withers.
        let base = Color::srgb(0.55, 0.85, 1.0);
        color.0 = if core.seated { base } else { base.mix(&Color::srgb(0.9, 0.5, 0.4), 0.5 + 0.5 * (1.0 - h.fraction())) };
    }
    let state = if core.seated {
        let home = core.holds(tf.translation, body.translation);
        format!("seated, Domain {:.0} m{}   (R at the Core: pick it up)", core.domain(), if home { " - you're home" } else { "" })
    } else if inv.count(Item::Core) > 0 {
        "carried: withering (hold it, RMB to seat it)".to_string()
    } else if core.taken.is_some() {
        "TAKEN: kill the thief!".to_string()
    } else if core.loose {
        "lying loose: withering (R at it to take it back)".to_string()
    } else {
        "lost".to_string()
    };
    let mut s = format!("CORE {:.0}/{:.0}  {}\n", h.current, h.max, state);
    if overseer.active {
        s += "OVERSEEING the Domain: WASD / Space / Ctrl to fly, C: back to the avatar\n";
        s += "  LMB: pick a respawn point up, RMB: set the selected kind's down (1-4)\n";
    } else if core.seated {
        s += "C: watch over the Domain as the Core\n";
    }
    if waves.running {
        let t = waves.time as u32;
        let (special, wait) = waves.next_special();
        s += &format!(
            "RUN {}:{:02}   horde {} (up to {})   next: {} in {}s\n",
            t / 60,
            t % 60,
            horde.iter().count(),
            Waves::cap(waves.time),
            special.name(),
            wait.max(0.0) as u32
        );
    } else {
        s += "Seat the Core to begin: the horde will come.\n";
    }
    let n = raiders.iter().count();
    s += &if n > 0 { format!("RAID: {n} heroes\n") } else { "N: call a raid\n".to_string() };
    for sp in Species::ALL {
        let l = essence.of(sp);
        if l.absorbed > 0 {
            let imprint = if l.imprinted(sp) { "imprinted".to_string() } else { format!("{}/{} to imprint", l.absorbed, sp.imprint_after()) };
            s += &format!("{}: {:.0} essence, {}\n", sp.name(), l.essence, imprint);
        }
        let (alive, growing) = brood.count(sp);
        if alive + growing > 0 {
            let back = if growing > 0 { format!(", {growing} growing back") } else { String::new() };
            s += &format!("  {} {}s guarding{}\n", alive, sp.name().to_lowercase(), back);
        }
        if sp.growable() && l.imprinted(sp) {
            s += &format!("  G: grow a {} ({:.0} essence)\n", sp.name().to_lowercase(), sp.cost());
        }
    }
    for (line, _) in &notices.lines {
        s += &format!("{line}\n");
    }
    if let Ok(mut t) = text.single_mut() {
        **t = s;
    }
    if let Ok(mut t) = banner.single_mut() {
        **t = notices.banner.as_ref().map_or(String::new(), |(b, _)| b.clone());
    }
}
