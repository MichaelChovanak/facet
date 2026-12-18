//! The living ecosystem's observer world (`--living`): the Living map
//! (`facet::living`), shaped by its World history, with the Present
//! running. Watched, not played (decision D3): no Core, raids or waves.
//!
//! Before the window opens, the World history runs for the seed (or its
//! Shaping Snapshot is loaded from `target/living`; the first run of a
//! seed takes a minute or two).
//!
//! Then the Greening grows the plants (or loads its Snapshot; the first
//! run of a seed takes a minute or two more).
//!
//! Flags: `--living-epoch landform|shaping|greening|present` opens the
//! world on that Epoch's result (landform: the raw terrain, unshaped, with
//! water run on it; shaping: the shaped ground, bare, with the Present
//! running water and soil; greening: the grown plants, with the Present
//! paused until Y; present, the default: the grown plants, with the
//! Present running, plants growing, seeding and dying each Year).
//! `--overlay NAME` starts with a field draped over the ground (moisture,
//! soil-depth, light, warmth, flow, water, height, relief, shade, cover,
//! or the plant maps species, forms, canopy, vigor). `--living-speed S`:
//! Seasons per second (4). `--living-greening-years G` caps the Greening
//! at G Years (as `--living-shape` does, sharing its Snapshot).
//! `--living-tuning PATH`: another tuning file (watched for changes like
//! the shipped one).
//!
//! You are an observer, not a body: you start flying `--living-height` m
//! (40) above the ground with no hands, hotbar or health. WASD flies,
//! Space and Ctrl rise and sink, Shift is three times as fast and the mouse
//! wheel sets the speed. F lands you to walk about (and dig a pit with the
//! clicks); F again takes off.
//!
//! Keys: O cycles the overlay. U shows the Column under the crosshair
//! (its Layers top down, water, Moisture, Light, Warmth, and its plant and
//! grass: Species and ancestry, age, height, vigor and what limits it). L drops test
//! Litter around the crosshair (it becomes Humus over the Years).
//! [ and ] slow down and speed up the Present; Y pauses it.

use bevy::prelude::*;
use facet::living::ecosystem::epochs::Epoch;
use facet::living::ecosystem::maps::Field;
use facet::living::ecosystem::{self, Tuning};
use facet::living::ecosystem::maps::FloraField;
use facet::living::{self, Living, LivingSetup, LivingWorld, Overlay};
use facet::{FirstPerson, FirstPersonCamera, Terrain};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crate::SEA_LEVEL;
use crate::args::{arg, flag};

/// --living (or --living-epoch): this world instead of the Dungeon Core's.
pub fn enabled() -> bool {
    flag("--living") || arg::<String>("--living-epoch").is_some()
}

const OVERLAYS: [Option<Overlay>; 15] = [
    None,
    Some(Overlay::Flora(FloraField::Species)),
    Some(Overlay::Flora(FloraField::Forms)),
    Some(Overlay::Flora(FloraField::Canopy)),
    Some(Overlay::Flora(FloraField::Vigor)),
    Some(Overlay::Ground(Field::Moisture)),
    Some(Overlay::Ground(Field::SoilDepth)),
    Some(Overlay::Ground(Field::Light)),
    Some(Overlay::Ground(Field::Warmth)),
    Some(Overlay::Ground(Field::Flow)),
    Some(Overlay::Ground(Field::Water)),
    Some(Overlay::Ground(Field::Height)),
    Some(Overlay::Ground(Field::Relief)),
    Some(Overlay::Ground(Field::Shade)),
    Some(Overlay::Ground(Field::Cover)),
];

/// Run (or load) the World history and build the generator and plugin
/// setup for it.
pub fn prepare(seed: u32) -> (Living, LivingSetup) {
    let tuning_path = arg::<String>("--living-tuning").map(PathBuf::from).unwrap_or_else(ecosystem::tuning::default_path);
    let tuning = Tuning::load(&tuning_path).unwrap_or_else(|e| {
        eprintln!("living: {e}; using the shipped tuning");
        Tuning::shipped()
    });
    let epoch = match arg::<String>("--living-epoch") {
        Some(name) => Epoch::parse(&name).unwrap_or_else(|| {
            eprintln!("living: no Epoch {name:?} (landform, shaping, greening or present); opening the Present");
            Epoch::Present
        }),
        None => Epoch::Present,
    };
    let epoch = if epoch == Epoch::Wilding {
        eprintln!("living: the Wilding isn't simulated yet (slice 2); opening the Present");
        Epoch::Present
    } else {
        epoch
    };
    let cache = Some(living::default_cache());
    eprintln!("living: World history for seed {seed} (a Shaping Snapshot is reused if one matches)...");
    let start = std::time::Instant::now();
    let w = living::history(seed, &tuning, SEA_LEVEL, cache.as_deref(), |_, step, rate| {
        if step.is_multiple_of(25) {
            eprintln!("  Shaping: Step {step}, mean change {rate:.4} m per century");
        }
    });
    eprintln!("living: ready in {:.1} s{}", start.elapsed().as_secs_f32(), if w.reused { " (Shaping from its Snapshot)" } else { "" });
    let looks = Arc::new(RwLock::new(tuning.clone()));
    let (opened, flora) = if epoch >= Epoch::Greening {
        eprintln!("living: the Greening (its Snapshot is reused if one matches)...");
        let start = std::time::Instant::now();
        let (g, mut f, report, reused) = ecosystem::greening::greened(&w.ground, &tuning, seed, living::HILLS_SOURCE, arg("--living-greening-years"), cache.as_deref(), |_, f| {
            if f.year.is_multiple_of(50) {
                eprintln!("  Greening: Year {}, {} Species", f.year, f.book.alive().count());
            }
        });
        eprintln!("living: plants ready in {:.1} s ({} Years{}), {} Species", start.elapsed().as_secs_f32(), report.years, if reused { ", from its Snapshot" } else { "" }, f.book.alive().count());
        f.evolve = false;
        (g, Some(Arc::new(RwLock::new(f))))
    } else if epoch >= Epoch::Shaping {
        (w.ground, None)
    } else {
        (w.landform.clone(), None)
    };
    let ground = Arc::new(RwLock::new(opened));
    let mut generator = Living::new(seed, ground.clone(), tuning.present.edge_blend);
    if let Some(f) = &flora {
        generator = generator.with_flora(f.clone(), looks.clone());
    }
    let overlay = arg::<String>("--overlay").and_then(|n| Overlay::parse(&n));
    let setup = LivingSetup {
        seed,
        sea_level: SEA_LEVEL,
        speed: arg("--living-speed").unwrap_or(4.0),
        tuning,
        tuning_path,
        cache,
        epoch,
        ground,
        flora,
        looks,
        stale: generator.stale.clone(),
        landform: w.landform,
        overlay,
    };
    (generator, setup)
}

pub struct LivingUiPlugin;

impl Plugin for LivingUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Inspect>()
            .add_systems(Startup, spawn_panel)
            .add_systems(Update, (observer, keys, panel).chain().after(facet::TerrainSet))
            // After the demo's `hold_item`, which arms whatever is in hand.
            .add_systems(PostUpdate, |mut combat: ResMut<facet::combat::Combat>, players: Query<&FirstPerson>| {
                combat.enabled = players.iter().next().is_some_and(|fp| !fp.flying);
            });
    }
}

#[derive(Resource, Default)]
struct Inspect {
    on: bool,
    text: Option<String>,
}

#[derive(Component)]
struct Panel;

fn spawn_panel(mut commands: Commands) {
    commands.spawn((
        Panel,
        Text::new(""),
        TextFont { font_size: bevy::text::FontSize::Px(14.0), ..default() },
        Node { position_type: PositionType::Absolute, right: px(12), top: px(10), ..default() },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
    ));
}

/// Where the crosshair meets the ground.
fn aim(terrain: &Terrain, players: &Query<(&FirstPerson, &Children)>, cams: &Query<&GlobalTransform, With<FirstPersonCamera>>) -> Option<Vec3> {
    let (fp, children) = players.iter().next()?;
    let cam = children.iter().find_map(|c| cams.get(c).ok())?;
    terrain.raycast(cam.translation(), fp.look_dir(), 300.0).map(|h| h.point)
}

/// The observer: once the spawn has found the ground, take off and rise
/// `--living-height` m; the wheel sets the flying speed.
fn observer(mut players: Query<(&mut FirstPerson, &mut Transform)>, scroll: Res<bevy::input::mouse::AccumulatedMouseScroll>, mut lifted: Local<bool>) {
    let Some((mut fp, mut tf)) = players.iter_mut().next() else { return };
    if !*lifted && fp.placed {
        *lifted = true;
        fp.flying = true;
        fp.tuning.fly_speed = 30.0;
        tf.translation.y += arg("--living-height").unwrap_or(40.0);
    }
    if fp.flying && scroll.delta.y != 0.0 {
        fp.tuning.fly_speed = (fp.tuning.fly_speed * 1.25f32.powf(scroll.delta.y.signum())).clamp(2.0, 400.0);
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut living: ResMut<LivingWorld>,
    mut inspect: ResMut<Inspect>,
    terrain: Res<Terrain>,
    players: Query<(&FirstPerson, &Children)>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
) {
    if keys.just_pressed(KeyCode::KeyO) {
        let k = OVERLAYS.iter().position(|o| *o == living.overlay).unwrap_or(0);
        living.set_overlay(OVERLAYS[(k + 1) % OVERLAYS.len()]);
    }
    if keys.just_pressed(KeyCode::KeyY) {
        living.paused = !living.paused;
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        living.speed = (living.speed * 2.0).min(256.0);
    }
    if keys.just_pressed(KeyCode::BracketLeft) {
        living.speed = (living.speed * 0.5).max(0.25);
    }
    if keys.just_pressed(KeyCode::KeyU) {
        inspect.on = !inspect.on;
    }
    let target = aim(&terrain, &players, &cams);
    if keys.just_pressed(KeyCode::KeyL)
        && let Some(p) = target
    {
        let n = living.drop_litter(p.x, p.z);
        living.note = Some((format!("dropped Litter on {n} Columns"), 3.0));
    }
    inspect.text = if inspect.on { target.and_then(|p| living.inspect(p.x, p.z)).or(Some("(aim at the Living map)".into())) } else { None };
}

fn panel(living: Res<LivingWorld>, inspect: Res<Inspect>, mut text: Query<&mut Text, With<Panel>>) {
    let Ok(mut text) = text.single_mut() else { return };
    let (year, season) = living.when();
    let clock = if living.epoch == Epoch::Landform {
        "Landform (unshaped; the Present doesn't run)".to_string()
    } else {
        format!("Present, Year {year}, {season}  ({} Seasons/s{})", living.speed, if living.paused { ", paused" } else { "" })
    };
    let overlay = living.overlay.map_or("none", |o| o.name());
    let mut s = format!("Living map, seed {}\n{clock}\nOverlay: {overlay}\nO overlay  U inspect  L drop Litter  [ ] time  Y pause\nWASD fly  Space/Ctrl up/down  Shift fast  wheel speed  F land", living.seed);
    if let Some((note, _)) = &living.note {
        s += &format!("\n{note}");
    }
    if let Some(i) = &inspect.text {
        s += "\n\n";
        s += i;
    }
    **text = s;
}
