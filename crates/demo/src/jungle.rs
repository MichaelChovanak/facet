//! Walk an authored glade (--jungle) or a seeded island (--island), fell
//! trees and sleep through a growth step.
//! Living plants own local fields. Soil and dead wood share the terrain.
//! The fixed stream anchor keeps all edited samples resident for the session.

mod growth;
mod island;
mod outcrop;
use growth::Stand;

use crate::args::{arg, flag};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use facet::player::{FirstPerson, Moves, step_walking};
use facet::field::{CHUNK, ChunkData, chunk_origin, quantize};
use facet::terrain::TerrainPlugin;
use facet::{Atmosphere, Generator, MeshSettings, Palette, StreamAnchor, Terrain, TerrainConfig, TerrainSet, mat};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const VOXEL: f32 = 0.25;
const ART: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../art/subjects/field-botany");
const CACHE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../art/.tools/field-botany");

#[derive(Clone)]
struct Plant {
    species: usize,
    root: IVec3,
    min: IVec3,
    size: IVec3,
    samples: Arc<[u8]>,
}

impl Plant {
    fn read(path: &Path) -> Self {
        let raw = fs::read(path).unwrap();
        // Two little-endian i32 triples, then (i8 density, u8 material) pairs.
        let word = |i: usize| i32::from_le_bytes(raw[i..i + 4].try_into().unwrap());
        let min = IVec3::new(word(0), word(4), word(8));
        let size = IVec3::new(word(12), word(16), word(20));
        assert_eq!(raw.len(), 24 + 2 * size.element_product() as usize);
        Self { species: 0, root: IVec3::ZERO, min, size, samples: Arc::from(&raw[24..]) }
    }
}

// Cache each authored density field once. Planted specimens share the
// template bytes, then own their live tissue and surface independently.
fn sample_fields(script: &Path, outputs: &[std::path::PathBuf], args: &[String]) {
    let newest = [script, &Path::new(ART).join("field.mjs")].iter()
        .map(|p| p.metadata().unwrap().modified().unwrap()).max().unwrap();
    if outputs.iter().all(|p| p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= newest)) { return; }
    println!("Sampling the jungle plants on the 25 cm grid…");
    let status = std::process::Command::new("node")
        .arg(script).args(args)
        .stdout(std::process::Stdio::null())
        .status().expect("Install Node.js to sample the jungle fields");
    assert!(status.success(), "Sampling failed for {}", script.display());
}

fn catalog(count: usize) -> Vec<Plant> {
    let cache = Path::new(CACHE);
    let mut fields: Vec<_> = (1..=count).map(|i| cache.join(format!("{i}.field"))).collect();
    fields.push(cache.join("palette.txt"));
    sample_fields(&Path::new(ART).join("plants.mjs"), &fields, &[]);
    fields[..count].iter().map(|path| Plant::read(path)).collect()
}

const SPIRE: usize = 30;
const HABITS: usize = 5;
const PHASES: usize = 4;

fn spires() -> &'static [Plant] {
    static FORMS: std::sync::OnceLock<Vec<Plant>> = std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/jungle/spires.mjs");
        let fields: Vec<_> = (0..HABITS*PHASES).map(|i| Path::new(CACHE).join(format!("spire-{i}.field"))).collect();
        sample_fields(&script, &fields, &[fields.len().to_string()]);
        fields.iter().map(|path| Plant::read(path)).collect()
    })
}

// Prefer an unused silhouette within 20 m. After all six are present,
// repeat whichever one is farthest away. The catalogue original is slot 5.
fn place(catalogue: &[Plant], sites: impl IntoIterator<Item = (usize, IVec3)>, seed: u32) -> Vec<Plant> {
    let mut previous = Vec::<(Vec2, usize)>::new();
    sites.into_iter().map(|(species, root)| {
        let mut template = &catalogue[species - 1];
        if species == SPIRE {
            let here = root.xz().as_vec2() * VOXEL;
            let mut spacing = [20.0_f32; HABITS + 1];
            for &(pos, form) in &previous {
                spacing[form] = spacing[form].min(here.distance(pos));
            }
            let roll = |stream| island::hash(seed ^ stream, root.x, root.z);
            let form = (0..=HABITS).max_by_key(|&i| (spacing[i].to_bits(), roll(3020 + i as u32).to_bits())).unwrap();
            previous.push((here, form));
            if form < HABITS {
                let phase = (roll(3030) * PHASES as f32) as usize;
                template = &spires()[phase * HABITS + form];
            }
        }
        let mut plant = template.clone();
        plant.species = species;
        plant.root = root;
        plant.min += root;
        plant
    }).collect()
}

// The trailhead flower also gives the cut replay a clear view of a stalk.
const RUNNER: Vec3 = Vec3::new(0., 0., 24.);
const STAR: Vec3 = Vec3::new(-5.25, 0., 21.75);

fn plantings() -> [Vec<Plant>; 2] {
    let beds = ["grove.json", "glade.json"].map(|name| {
        serde_json::from_slice::<Vec<(usize, f32, f32)>>(&fs::read(Path::new(ART).join(name)).unwrap()).unwrap()
    });
    let catalog = catalog(beds.iter().flatten().map(|row| row.0).max().unwrap_or(0));
    // Two accessible trailhead trunks and a patch of ankle-high plants
    // across the crown's landing area.
    let herbs = [(15, -11.25, 16.), (13, -9.25, 20.), (14, -11.5, 20.5), (13, -9.5, 21.75)];
    let seed = arg("--seed").unwrap_or(7);
    beds.map(|rows| {
        let sites = rows.into_iter().chain(outcrop::plants()).chain(herbs)
            .chain([(15, RUNNER.x, RUNNER.z), (5, STAR.x, STAR.z), (29, -1.75, 16.), (32, 6.5, 16.)])
            .map(|(id, x, z)| (id, outcrop::root((Vec3::new(x, 0., z) / VOXEL).round().as_ivec3())));
        place(&catalog, sites, seed)
    })
}

fn palette(calm: bool, island: bool) -> Palette {
    let mut p = Palette::default();
    let mut set = |id: usize, hex: &str, factor: f32| {
        let rgb = Srgba::hex(hex).unwrap();
        p.looks[id].top = rgb.into();
        p.looks[id].side = Color::srgb(rgb.red * factor, rgb.green * factor, rgb.blue * factor);
    };
    let path = if calm { Path::new(ART).join("glade.txt") } else { Path::new(CACHE).join("palette.txt") };
    for line in fs::read_to_string(path).unwrap().lines() {
        let (id, hex) = line.split_once(' ').unwrap();
        set(id.parse().unwrap(), hex, if calm { 0.94 } else { 0.86 });
    }
    set(mat::SAND as usize, "e1bd7e", 0.89);
    set(mat::SUBSOIL as usize, "8a8261", 0.83);
    set(mat::BRICK as usize, "de8435", 0.77);
    set(mat::STONE as usize, "4e6056", 0.78);
    set(mat::GRAVEL as usize, "707054", 0.84);
    set(mat::LITTER as usize, "765630", 0.74);
    set(growth::MULCH as usize, "514427", 0.81);
    set(growth::MULCH as usize + 1, "866234", 0.78);
    set(growth::MULCH as usize + 2, "664b2c", 0.76);
    set(growth::MULCH as usize + 3, "63522e", 0.81);
    if calm {
        set(mat::SOIL as usize, "737645", 0.91);
        set(mat::BARE_SOIL as usize, "766943", 0.91);
        set(mat::HUMUS as usize, "67693e", 0.91);
    } else {
        set(mat::SOIL as usize, "51632d", 0.75);
        set(mat::BARE_SOIL as usize, "58452e", 0.78);
        set(mat::HUMUS as usize, "3c4526", 0.82);
    }
    if island { set(mat::BARE_SOIL as usize, "c39152", 0.89); }
    if calm { p.facet_jitter *= 0.35; }
    p
}

#[derive(Resource, Clone)]
struct Jungle {
    island: Option<Arc<island::Island>>,
    beds: Arc<[Vec<Plant>; 2]>,
    calm: Arc<AtomicBool>,
}

impl Jungle {
    fn stand(&self) -> Stand {
        let bed = &self.beds[self.calm.load(Ordering::Relaxed) as usize];
        match &self.island {
            Some(map) => Stand::plant(bed, Some(&map.seeds)),
            None => Stand::new(bed),
        }
    }

    fn camera(&self, view: u8) -> Transform {
        self.island.as_ref().map_or_else(|| viewpoint(view), |map| map.start(view))
    }
}

impl Generator for Jungle {
    fn ground(&self, x: f32, z: f32) -> Option<(f32, u8)> {
        self.island.as_ref()?.ground(x,z)
    }

    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        if let Some(map) = &self.island { return map.generate(chunk, voxel); }
        let origin = chunk_origin(chunk);
        let mut data = ChunkData::air();
        if origin.y <= 0 {
            for z in 0..=CHUNK {
                for x in 0..=CHUNK {
                    let wx = (x + origin.x) as f32 * voxel;
                    let wz = (z + origin.z) as f32 * voxel;
                    let a = (wx * 1.8 + wz * 0.6).sin() + (wx * 0.87 - wz * 1.5).cos() + 0.4 * (wx * 4.0 + wz * 2.8).cos();
                    let ground = if a > 0.65 { mat::SOIL } else if a > -0.65 { mat::HUMUS } else { mat::BARE_SOIL };
                    let rock = outcrop::surface(origin + IVec3::new(x,0,z));
                    let (height, top) = rock.unwrap_or((0.055 + a*0.05,ground));
                    for y in 0..=CHUNK {
                        let q = quantize(height / voxel - (origin.y + y) as f32);
                        if q <= -127 {
                            break;
                        }
                        let m = if rock.is_some() && height > 0.2 && height - (origin.y+y) as f32*voxel > 0.35 {
                            mat::STONE
                        } else { top };
                        data.set(IVec3::new(x, y, z), q, m);
                    }
                }
            }
        }
        data.compact()
    }
}

fn viewpoint(view: u8) -> Transform {
    match view {
        0 => Transform::from_xyz(15.6, 4.55, -26.8).looking_at(Vec3::new(22.6, 1.5, -23.4), Vec3::Y),
        2 => Transform::from_xyz(0., 1.7, 11.75).looking_at(Vec3::new(0., 2.1, 0.), Vec3::Y),
        3 => Transform::from_xyz(4., 23., 24.).looking_at(Vec3::new(0., 3., -2.), Vec3::Y),
        4 => Transform::from_xyz(-0.5, 1.85, 20.5).looking_at(Vec3::new(-0.65, 1.4, 16.), Vec3::Y),
        5 => Transform::from_xyz(-5.8, 10.5, 37.).looking_at(Vec3::new(-5.8, 5.1, 18.), Vec3::Y),
        6 => Transform::from_xyz(5.5, 1.85, 11.5).looking_at(Vec3::new(6.5, 1.4, 16.), Vec3::Y),
        11 => Transform::from_xyz(-7.3, 5.6, 30.5).looking_at(STAR + Vec3::Y * 1.2, Vec3::Y),
        12 => Transform::from_xyz(2.0, 4.5, 28.).looking_at(RUNNER + Vec3::new(1.6, 0.25, -0.65), Vec3::Y),
        10 => Transform::from_xyz(-6.7, 3.35, 26.5).looking_at(STAR + Vec3::Y * 1.56, Vec3::Y),
        9 => Transform::from_xyz(-15.9, 4.4, 28.4).looking_at(Vec3::new(-9.6, 2.53, 17.), Vec3::Y),
        8 => Transform::from_xyz(11.3, 5.45, 26.2).looking_at(Vec3::new(10.95, 2.28, 15.6), Vec3::Y),
        7 => Transform::from_xyz(10.8, 8.7, 34.).looking_at(Vec3::new(10.8, 5., 16.), Vec3::Y),
        _ => {
            let center = Vec3::new(0., 2.95, -5.);
            let dir = Quat::from_rotation_y(-0.023) * Quat::from_rotation_x(-0.111) * Vec3::Z;
            Transform::from_translation(center + dir * 17.62).looking_at(center, Vec3::Y)
        }
    }
}

fn title(calm: bool, island: bool) -> String {
    let bed = if island { "Sun Gate Island" } else if calm { "Glade" } else { "Grove" };
    format!("Facet  |  {bed}   •   Q fell    E sleep    T dusk    H controls")
}

fn setup(mut commands: Commands, jungle: Res<Jungle>, mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>) {
    if let Some(map) = &jungle.island {
        island::ocean(map, &mut commands, &mut meshes, &mut materials);
    }
    // Keep the whole garden resident, even when flying over the canopy.
    commands.spawn((StreamAnchor, Transform::default()));
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: 0.93, near: 0.05, ..default() }),
        jungle.camera(start_view()),
        DistanceFog::default(),
    ));
    let a = Atmosphere::default();
    commands.insert_resource(ClearColor(a.sky));
    commands.insert_resource(bevy::light::GlobalAmbientLight { color: a.ambient, brightness: a.ambient_brightness * 1.72, ..default() });
    commands.spawn((
        DirectionalLight { color: a.sun_color, illuminance: a.sun_lux, shadow_maps_enabled: true, ..default() },
        bevy::light::CascadeShadowConfigBuilder { num_cascades: 3, first_cascade_far_bound: 14., maximum_distance: if jungle.island.is_some() { 195. } else { 110. }, ..default() }.build(),
        Transform::default().looking_to(Vec3::new(0.47, -0.93, -0.47), Vec3::Y),
    ));
}

fn restore(terrain: &mut Terrain, all: bool) {
    terrain.object_colliders.clear();
    let changed: Vec<_> = terrain.chunks.iter().filter_map(|(&c, s)| (all || s.edited).then_some(c)).collect();
    for c in changed {
        terrain.chunks.get_mut(&c).unwrap().edited = false;
        terrain.refresh(c);
    }
}

// Ten seconds per daylight hour, followed by a minute of gathering fog.
const SUNSET: f32 = 120.;
const EXHAUSTION: f32 = 180.;

fn start_view() -> u8 {
    arg("--jungle-view").unwrap_or(4)
}

#[derive(Resource)]
struct Visit {
    body: FirstPerson,
    day: u32,
    elapsed: f32,
    sleep: Option<f32>,
    message: String,
    remaining: f32,
    hud: bool,
    moisture: bool,
    reached_gate: bool,
    reached_court: bool,
}

impl Visit {
    fn new(view: u8) -> Self {
        let mut body = FirstPerson { flying: matches!(view, 0 | 1 | 3 | 5 | 7..=12), ..default() };
        body.tuning.walk_speed = 3.3;
        body.tuning.sprint_speed = 6.;
        Self {
            body, day: 1, elapsed: 0., sleep: None, message: String::new(), remaining: 0., hud: true, moisture: view == 0,
            reached_gate: false, reached_court: false,
        }
    }

    fn notify(&mut self, message: String) {
        self.message = message;
        self.remaining = 4.;
    }

    fn advance(&mut self, stand: &mut Stand, terrain: &Terrain, until: f32) {
        let daylight = (until.min(SUNSET) - self.elapsed.min(SUNSET)) / SUNSET;
        stand.daylight(terrain, daylight);
        self.elapsed = until;
    }

    fn dawn(&mut self, stand: &mut Stand, terrain: &mut Terrain, eye: Vec3) {
        // Sleeping early simulates the unspent daylight with the current
        // canopy. Already-earned light remains credited to its owner.
        stand.finish_litter(terrain);
        self.advance(stand, terrain, EXHAUSTION);
        self.notify(stand.night(terrain, eye));
        self.day += 1;
        self.elapsed = 0.;
        self.body.velocity = Vec3::ZERO;
        stand.daylight(terrain, 0.);
    }

    fn darkness(&self) -> f32 {
        ((self.elapsed - 95.) / (EXHAUSTION - 95.)).clamp(0., 1.)
    }

    fn walk(&mut self, camera: &mut Transform, keys: &ButtonInput<KeyCode>, terrain: &Terrain, dt: f32, map: Option<&island::Island>) {
        use KeyCode::*;
        if keys.just_pressed(KeyF) {
            self.body.flying = !self.body.flying;
            self.body.velocity = Vec3::ZERO;
        }
        let axis = |a, b| keys.pressed(a) as i8 as f32 - keys.pressed(b) as i8 as f32;
        let input = Vec2::new(axis(KeyD, KeyA), axis(KeyW, KeyS));
        let sprint = keys.pressed(ShiftLeft);
        let vigor = 1. - 0.68 * self.darkness().powi(2);
        let mut eye = camera.translation;
        if self.body.flying {
            let forward = camera.forward().with_y(0.).normalize_or_zero();
            let dir = forward * input.y + *camera.right() * input.x + Vec3::Y * axis(Space, ControlLeft);
            eye += dir.normalize_or_zero() * if sprint { 10. } else { 3. } * dt * vigor;
            eye.y = eye.y.clamp(0.35, if map.is_some() { 140. } else { 30. });
        } else {
            let fp = &mut self.body;
            fp.yaw = camera.rotation.to_euler(EulerRot::YXZ).0;
            fp.speed_scale = vigor;
            let mut feet = eye - Vec3::Y * fp.eye_height();
            let moves = Moves {
                input, sprint, jump: keys.just_pressed(Space), crouch: keys.pressed(ControlLeft), dodge: false,
            };
            if !terrain.colliders.is_empty() {
                step_walking(fp, &mut feet, moves, dt.min(0.05), terrain, &mut Vec::new());
            }
            eye = feet + Vec3::Y * fp.eye_height();
        }
        if let Some(map) = map {
            if !self.body.flying && !map.walkable(eye) {
                if map.walkable(camera.translation) {
                    eye.x = camera.translation.x;
                    eye.z = camera.translation.z;
                } else {
                    *camera = map.start(4);
                    self.body = Self::new(4).body;
                    return;
                }
            }
            eye.x = eye.x.clamp(-110.,110.);
            eye.z = eye.z.clamp(-110.,110.);
        } else {
            eye.x = eye.x.clamp(-26., 26.);
            eye.z = eye.z.clamp(-28., if self.body.flying { 37. } else { 28. });
        }
        camera.translation = eye;
        for (k, view) in [(Digit0, 0), (Digit1, 1), (Digit2, 2), (Digit3, 3), (Digit4, 4), (Digit5, 5), (Digit6, 6), (Digit7, 7), (Digit8, 8), (Digit9, 9)] {
            if keys.just_pressed(k) || camera.translation.y < -4. {
                let view = if camera.translation.y < -4. { 4 } else { view };
                if view == 0 { self.moisture = true; }
                *camera = map.map_or_else(|| viewpoint(view), |map| map.start(view));
                self.body = Self::new(view).body;
                break;
            }
        }
    }
}

fn explore(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut window: Single<&mut Window>,
    camera: Single<(&Camera, &GlobalTransform, &mut Transform), With<Camera3d>>,
    jungle: Res<Jungle>,
    mut terrain: ResMut<Terrain>,
    mut colors: ResMut<Palette>,
    mut visit: ResMut<Visit>,
    mut stand: ResMut<Stand>,
    mut exit: MessageWriter<AppExit>,
) {
    use KeyCode::*;
    let (camera, global, mut tf) = camera.into_inner();
    if keys.just_pressed(Escape) { exit.write(AppExit::Success); }
    if keys.just_pressed(KeyM) { visit.moisture = !visit.moisture; }
    if keys.just_pressed(KeyH) { visit.hud = !visit.hud; }
    if terrain.chunks.is_empty() { return; }
    let dt = time.delta_secs();
    if let Some(previous) = visit.sleep {
        let elapsed = previous + dt;
        if previous < 0.55 && elapsed >= 0.55 {
            visit.dawn(&mut stand, &mut terrain, tf.translation);
        }
        visit.sleep = (elapsed < 1.35).then_some(elapsed);
        return;
    }
    if buttons.pressed(MouseButton::Right) {
        let (yaw, pitch, _) = tf.rotation.to_euler(EulerRot::YXZ);
        let d = motion.delta * 0.003;
        tf.rotation = Quat::from_euler(EulerRot::YXZ, yaw - d.x, (pitch - d.y).clamp(-1.55, 1.55), 0.);
    }
    visit.walk(&mut tf, &keys, &terrain, dt, jungle.island.as_deref());
    if jungle.island.is_some() && !visit.body.flying {
        if tf.translation.distance(island::GATE) < 4. { visit.reached_gate = true; }
        if visit.reached_gate && !visit.reached_court && tf.translation.distance(island::COURT) < 5. {
            visit.reached_court = true;
            visit.notify("Sun Court   /   Both landmarks discovered".into());
        }
    }
    let swap = keys.just_pressed(KeyC);
    if swap { jungle.calm.fetch_xor(true, Ordering::Relaxed); }
    if swap || keys.just_pressed(KeyR) {
        let calm = jungle.calm.load(Ordering::Relaxed);
        if swap {
            window.title = title(calm, jungle.island.is_some());
            *colors = palette(calm, jungle.island.is_some());
        }
        restore(&mut terrain, swap);
        *stand = jungle.stand();
        *visit = Visit::new(start_view());
        *tf = jungle.camera(start_view());
        return;
    }

    let until = if keys.just_pressed(KeyT) && visit.elapsed < SUNSET { SUNSET + 10. } else { visit.elapsed + dt };
    visit.advance(&mut stand, &terrain, until);
    visit.remaining -= dt;
    if keys.just_pressed(KeyE) || until >= EXHAUSTION {
        visit.sleep = Some(0.);
    } else if keys.just_pressed(KeyQ) {
        let message = match stand.target(&tf) {
            Some(i) => stand.fell(&mut terrain, i, tf.translation),
            None => "Face a tree within 5.5 m".into(),
        };
        visit.notify(message);
    } else if buttons.just_pressed(MouseButton::Left)
        && let Some(pos) = window.cursor_position()
        && let Ok(ray) = camera.viewport_to_world(global, pos)
        && let Some((owner, point)) = Stand::pick(&terrain, ray.origin, *ray.direction, if visit.body.flying { 45. } else { 5.5 })
        && let Some(message) = stand.carve(&mut terrain, owner, point)
    {
        visit.notify(message);
    }
}

fn atmosphere(
    visit: Res<Visit>,
    jungle: Res<Jungle>,
    mut sky: ResMut<ClearColor>,
    mut ambient: ResMut<bevy::light::GlobalAmbientLight>,
    mut sun: Single<&mut DirectionalLight>,
    camera: Single<(&Transform, &mut DistanceFog), With<Camera3d>>,
) {
    let a = Atmosphere::default();
    let calm = jungle.calm.load(Ordering::Relaxed);
    let d = visit.darkness();
    let dusk = (1. - (d * 3. - 1.).abs()).max(0.);
    let night = Color::srgb(0.035, 0.067, 0.112);
    let blue = Color::srgb(0.34, 0.46, 0.73);
    let from = if calm { Color::srgb(0.54, 0.71, 0.68) } else { a.sky };
    sky.0 = from.mix(&night, d);
    ambient.color = a.ambient.mix(&blue, d);
    ambient.brightness = a.ambient_brightness * (1.72 - 1.48 * d);
    sun.illuminance = a.sun_lux * (1. - d).powi(3);
    sun.color = a.sun_color.mix(&Color::srgb(1., 0.52, 0.22), dusk);
    let (camera, mut fog) = camera.into_inner();
    let daytime = if jungle.island.is_some() { from } else if calm { Color::srgb(0.39, 0.62, 0.59) } else { a.sky };
    fog.color = daytime.mix(&night, d);
    let (start, end) = if jungle.island.is_some() {
        let high = ((camera.translation.y - 12.) / 46.).clamp(0., 1.);
        (17. + 80. * high, 77. + 201. * high)
    } else if calm { (9., 53.) } else { (53., 80.) };
    fog.falloff = FogFalloff::Linear {
        start: start * (1. - d).powi(4),
        end: 3.4 + (end - 3.4) * (1. - d).powi(3),
    };
}

#[derive(Component)]
enum Caption { Clock, Action, Water, Probe, Keys }

#[derive(Component)]
struct Fade;

fn setup_hud(mut commands: Commands) {
    for (label, size, top, bottom) in [
        (Caption::Clock, 17., px(20), Val::Auto),
        (Caption::Action, 15., px(60), Val::Auto),
        (Caption::Water, 15., px(100), Val::Auto),
        (Caption::Keys, 14., Val::Auto, px(18)),
    ] {
        commands.spawn((
            label, Text::new(""), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() },
            TextColor(Color::srgb(0.97, 0.94, 0.78)),
            BackgroundColor(Color::srgba(0.018, 0.073, 0.066, 0.82)),
            Node {
                position_type: PositionType::Absolute, left: px(20), top, bottom,
                padding: UiRect::axes(px(13), px(7)), max_width: percent(96.), ..default()
            },
        ));
    }
    commands.spawn((
        Caption::Probe, Text::new("+"), TextColor(Color::srgb(1., 0.95, 0.75)),
        TextFont { font_size: bevy::text::FontSize::Px(21.), ..default() },
        Node { position_type: PositionType::Absolute, left: percent(50.), top: percent(50.),
            margin: UiRect::new(px(-6), px(0), px(-13), px(0)), ..default() },
    ));
    commands.spawn((
        Fade, Node { position_type: PositionType::Absolute, width: percent(100.), height: percent(100.), ..default() },
        BackgroundColor(Color::NONE), GlobalZIndex(20),
    ));
}

fn hud(
    jungle: Res<Jungle>, terrain: Res<Terrain>, visit: Res<Visit>, stand: Res<Stand>, camera: Single<&Transform, With<Camera3d>>,
    mut labels: Query<(&Caption, &mut Text, &mut Visibility)>,
    mut fade: Single<&mut BackgroundColor, With<Fade>>,
) {
    let opacity = visit.sleep.map_or(0., |s| (s / 0.42).min((1.35 - s) / 0.48).clamp(0., 1.));
    fade.0 = Color::srgba(0.005, 0.014, 0.02, opacity);
    let hour = 6. + visit.elapsed / 10.;
    let phase = match hour as u32 {
        0..=10 => "Morning", 11..=15 => "Daylight", 16..=17 => "Dusk", 18..=20 => "Nightfall", _ => "Deep mist",
    };
    for (label, mut text, mut visible) in &mut labels {
        let line = match label {
            Caption::Clock => format!("DAY  {:02}    /    {:02}:{:02}    /    {phase}", visit.day, hour as u32, (hour.fract() * 60.) as u32),
            Caption::Action if visit.remaining > 0. => visit.message.clone(),
            Caption::Action if hour >= 18. => format!("Exhaustion in {:.0} s    /    E  Sleep until dawn", (EXHAUSTION - visit.elapsed).max(0.)),
            Caption::Action => {
                let target = stand.inspect(&camera);
                if !target.is_empty() || jungle.island.is_none() { target }
                else if visit.reached_court { String::new() }
                else {
                    let (name, goal) = if visit.reached_gate { ("Sun Court",island::COURT) } else { ("Sun Gate",island::GATE) };
                    format!("Follow the ochre trail to {name}    {:.0} m", goal.xz().distance(camera.translation.xz()))
                }
            }
            Caption::Probe => if visit.moisture { "+".into() } else { String::new() },
            Caption::Water => if visit.moisture { stand.water_info(&terrain, &camera) } else { String::new() },
            Caption::Keys => {
                let mode = if visit.body.flying { "F  Walk" } else { "F  Fly" };
                format!("WASD  Move     Right drag  Look     Click  Carve     Q  Fell     E  Sleep     T  Nightfall     {mode}     M  Moisture     H  Hide")
            }
        };
        *visible = if visit.hud && !line.is_empty() { Visibility::Visible } else { Visibility::Hidden };
        if text.0 != line { text.0 = line; }
    }
}

// Optional deterministic replay for checking the gap from the same camera
// over several mornings. One dawn per frame lets TerrainSet finish its work.
#[derive(Resource)]
struct Replay { nights: u32, cut: bool, split: bool, delay: u32, recording: bool }

fn replay(
    mut replay: ResMut<Replay>, mut visit: ResMut<Visit>, mut stand: ResMut<Stand>,
    mut terrain: ResMut<Terrain>, camera: Single<&Transform, With<Camera3d>>,
) {
    if terrain.chunks.is_empty() { return; }
    if replay.delay > 0 {
        replay.delay -= 1;
        return;
    }
    if !replay.cut {
        let aim = viewpoint(if matches!(start_view(), 6..=8) { 6 } else { 4 });
        if !flag("--island") && start_view() == 10 {
            let dir = (STAR + Vec3::new(0.13, 1.25, 0.) - camera.translation).normalize();
            if let Some((Some(owner), hit)) = Stand::pick(&terrain, camera.translation, dir, 5.5) {
                stand.carve(&mut terrain, Some(owner), hit);
            }
        } else if !flag("--island") && matches!(start_view(), 1..=9) && let Some(i) = stand.target(&aim) {
            visit.notify(stand.fell(&mut terrain, i, aim.translation));
        }
        replay.cut = true;
    } else if replay.nights > 0 && !stand.falling() {
        // In the runner replay the first daughter has time to take root
        // before a normal, owner-selected cut across the connecting stem.
        if !flag("--island") && start_view() == 12 && visit.day >= 11 && !replay.split
            && let Some(message) = stand.cut_runner_link(&mut terrain, RUNNER)
        {
            visit.notify(message);
            replay.split = true;
            return;
        }
        visit.dawn(&mut stand, &mut terrain, camera.translation);
        replay.nights -= 1;
        if replay.recording { replay.delay = 10; }
    }
}

pub fn run() {
    let on_island = flag("--island");
    let calm = on_island || flag("--calm");
    let (island, beds) = if on_island {
        let mut map = island::Island::new(arg("--seed").unwrap_or(7));
        let plants = map.plants();
        println!("Island   /   {} established plants    {} seedlings", plants.len(), map.seeds.len());
        (Some(Arc::new(map)), [plants.clone(), plants])
    } else { (None, plantings()) };
    let jungle = Jungle {
        island, beds: Arc::new(beds),
        calm: Arc::new(AtomicBool::new(calm)),
    };
    let mut app = App::new();
    let reach = if on_island { 76. } else { 40. };
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window { title: title(calm, on_island), resolution: (1280, 720).into(), ..default() }),
        ..default()
    }))
    .insert_resource(palette(calm, on_island))
    .insert_resource(jungle.stand())
    .insert_resource(Visit::new(start_view()))
    .insert_resource(jungle.clone())
    .add_plugins(TerrainPlugin {
        generator: Arc::new(jungle),
        settings: MeshSettings { voxel_size: VOXEL, interpolation: 1. },
        // Small, fixed layout. Finish its queued work before showing a different planting.
        config: TerrainConfig {
            view_distance: reach, collision_distance: reach, min_y: -8., max_y: if on_island { 40. } else { 24. }, lod_levels: 0,
            max_gen_tasks: 4096, max_mesh_tasks: 4096, upload_budget: usize::MAX, blocking: true, ..default()
        },
    })
    .add_systems(Startup, (setup, setup_hud))
    .add_systems(Update, explore.before(TerrainSet))
    .add_systems(Update, (growth::animate, growth::slump, growth::disperse, growth::sync).chain().after(explore).before(TerrainSet))
    .add_systems(Update, (atmosphere, hud).after(TerrainSet));
    let burst = arg::<u32>("--burst").unwrap_or(1).max(1);
    let recording = burst > 1 && flag("--shot");
    if let Some(hz) = arg::<u32>("--fixed").filter(|&hz| hz > 0) {
        let step = std::time::Duration::from_secs_f64(1. / hz as f64);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step));
    }
    if let Some(nights) = arg::<u32>("--jungle-days") {
        app.insert_resource(Replay { nights, cut: false, split: false, recording, delay: if recording { 110 } else { 0 } })
            .add_systems(Update, replay.after(explore).before(growth::animate));
    }
    if recording { app.world_mut().resource_mut::<Visit>().hud = false; }
    if let Some(hour) = arg::<f32>("--jungle-hour").filter(|t| t.is_finite()) {
        let start = (hour.clamp(6., 23.9) - 6.) * 10.;
        let mut started = false;
        app.add_systems(Update, (move |mut visit: ResMut<Visit>, mut stand: ResMut<Stand>, terrain: Res<Terrain>| {
            if !started && !terrain.chunks.is_empty() {
                visit.advance(&mut stand, &terrain, start);
                started = true;
            }
        }).before(explore));
    }
    if let Some(path) = arg::<String>("--shot") {
        use bevy::render::view::screenshot::{Screenshot, save_to_disk};
        let mut frames = 0;
        app.add_systems(Update, move |mut commands: Commands, mut exit: MessageWriter<AppExit>| {
            frames += 1;
            if frames >= 90 && frames - 90 < burst {
                let name = if burst > 1 {
                    format!("{}_{:03}.png", path.trim_end_matches(".png"), frames - 90)
                } else { path.clone() };
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk(name));
            }
            if frames == 134 + burst {
                exit.write(AppExit::Success);
            }
        });
    }
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "loads the field botany catalogue or runs Node.js"]
    fn a_group_of_spires_uses_distinct_silhouettes_and_repeats_on_reset() {
        let library = catalog(32);
        let sites = (0..=HABITS).map(|i| (SPIRE, IVec3::new(i as i32 * 12, 0, 0)));
        let first = place(&library, sites.clone(), 7);
        let reset = place(&library, sites, 7);
        let mut habits = std::collections::HashSet::new();
        for (a,b) in first.iter().zip(reset.iter()) {
            assert_eq!(a.species, SPIRE);
            assert_eq!(a.min, b.min);
            assert_eq!(a.samples, b.samples);
            let form = spires().iter().position(|f| Arc::ptr_eq(&f.samples, &a.samples));
            let habit = form.map_or(HABITS, |i| i % HABITS);
            assert!(habits.insert(habit));
        }
        assert_eq!(habits.len(), HABITS + 1);
    }

    #[test]
    fn cutting_a_local_field_at_four_chunk_corners_keeps_terrain_clear() {
        // A single stem, exactly on both horizontal chunk boundaries.
        let stem = Plant {
            species: 29,
            root: IVec3::ZERO,
            min: IVec3::ZERO,
            size: IVec3::new(1, 10, 1),
            samples: [90, mat::PLANT_BARK].repeat(10).into(),
        };
        let jungle = Jungle {
            island: None,
            beds: Arc::new([vec![stem], vec![]]),
            calm: Arc::new(AtomicBool::new(false)),
        };
        let mut terrain = Terrain::new(Arc::new(jungle.clone()), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        let colors = Palette::default();
        for x in -1..=0 {
            for y in -1..=0 {
                for z in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &colors);
                }
            }
        }
        let mut stand = Stand::new(&jungle.beds[0]);
        let mut world = World::new();
        let id = world.spawn_empty().id();
        let eye = Vec3::new(0., 1., 2.);
        stand.register_for_test(0, id, &mut terrain, &colors);
        assert!(terrain.raycast_object(eye, Vec3::NEG_Z, 4.).is_some());
        stand.carve(&mut terrain, Some(id), Vec3::Y);
        assert!(stand.falling());
        for x in -1..=0 {
            for z in -1..=0 {
                let c = IVec3::new(x, 0, z);
                assert!(terrain.chunks[&c].data.get(IVec3::Y * 4 - chunk_origin(c)).0 <= 0);
            }
        }
        restore(&mut terrain, true);
        assert!(terrain.object_colliders.is_empty());
    }
}
