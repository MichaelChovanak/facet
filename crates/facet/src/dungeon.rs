//! The dungeon Core: the crystal heart the game defends (see
//! `docs/design.md`).
//!
//! - **Carried or seated.** There is one [`Core`] entity. While an
//!   inventory holds `Item::Core` it rides with that holder, hidden, and
//!   drains (`DRAIN` health a second): outside a Domain it's withering.
//!   Seated ([`seat`]) it hovers over the spot, grows its **Domain** (a
//!   sphere `Core::radius` across, blooming out over `BLOOM_TIME` as it
//!   lays roots) and slowly heals. [`pick_up`] pulls the roots up again.
//! - **The Domain** shows as white motes ([`Mote`]): half hang on its
//!   edge so the boundary reads, half drift steadily inward and crowd
//!   round the Core, so the Domain itself points the way to it.
//! - **Kept clear** ([`crowds`]): nothing can be built within `CLEARANCE`
//!   of the Core (walling it in is fine; burying it isn't).
//! - **Respawn points.** Every mob has a point it regrows at and goes back
//!   to when there's nothing to hunt (`Place::post`; a new one's is beside
//!   the Core). From the
//!   overseer view the Core can pick a point up into its own inventory
//!   ([`stash`]: the mob lives on, but won't regrow if it falls) and [`post`]
//!   it somewhere else in the Domain (the mob, if alive, moves its guard
//!   there).
//! - **Absorb.** Whatever dies inside the Domain, or inside the Avatar's
//!   **Aura** (`AURA_RADIUS` around whoever carries the Core, or the
//!   player), flows into the Core: [`Essence`] of its species (wisps stream
//!   from the body to the Core). Absorbing `Species::imprint_after` of a
//!   species **imprints** it (later: the Core can spawn it).
//! - **Mobs.** With a species imprinted, the Core grows mobs of it
//!   ([`grow`], costing `Species::cost` Essence): they guard the Domain
//!   ([`Mob`]; slimes hunt wild things inside it). The [`Brood`] keeps each
//!   one's place: a mob that dies gives back `REFUND` of its cost and grows
//!   again at the Core after `REGROW_TIME`, once the Essence is there.
//! - **Overseer.** While seated, the Core can watch over its Domain: the
//!   camera leaves the Avatar (which stands idle, `FirstPerson::idle`) and
//!   flies free inside the Domain sphere ([`Overseer`], [`oversee`]).
//! - **Shattered.** At zero health the Core sends [`CoreShattered`]; what
//!   that means (the run is over) is up to the game.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::CursorOptions;

use crate::human::Human;
use crate::inventory::{Inventory, Item};
use crate::lowpoly::{MeshBuilder, Rng};
use crate::player::{FirstPerson, FirstPersonCamera, cursor_locked};
use crate::slime::{Slime, SlimeAssets};
use crate::stats::{DamageSet, Died, Health};

/// The Core's health (wild things bite it).
pub const CORE_HEALTH: f32 = 300.0;
/// Health a second lost while carried (outside any Domain): ~3 minutes
/// from full.
pub const DRAIN: f32 = 1.6;
/// Health a second regained while seated.
pub const HEAL: f32 = 1.5;
/// A newly seated Core's Domain radius (m).
pub const DOMAIN_RADIUS: f32 = 14.0;
/// The Avatar's Aura: kills this close to it are absorbed anywhere (m).
pub const AURA_RADIUS: f32 = 5.0;
/// Seconds for a seated Core's Domain to bloom out to full size (and to
/// wither back when it's picked up).
pub const BLOOM_TIME: f32 = 2.5;
/// How high a seated Core hovers over the spot it was set on (m).
pub const HOVER: f32 = 1.3;
/// White motes showing the Domain.
const MOTES: usize = 1100;
/// How fast the inward motes drift toward the Core (m/s).
const MOTE_FLOW: f32 = 0.8;
/// Nothing can be built this close to the Core (m from its center).
pub const CLEARANCE: f32 = 1.5;

/// Would building `shape` crowd the Core (at `core_at`)? Walls round it are
/// fine; burying it isn't.
pub fn crowds(core: &Core, core_at: Vec3, shape: &crate::query::Shape) -> bool {
    (core.seated || core.loose) && shape.distance(core_at) < CLEARANCE
}

#[derive(Component, Clone, Debug)]
pub struct Core {
    /// Seated (rooted, with a Domain) or carried.
    pub seated: bool,
    /// The Domain's full radius (m).
    pub radius: f32,
    /// How far the Domain has bloomed out (0..1).
    pub bloom: f32,
    /// Where it was seated, or lies loose (the ground under it).
    pub seat: Vec3,
    /// A raider has it and is making off with it.
    pub taken: Option<Entity>,
    /// Lying on the ground where a thief fell (pick it up again).
    pub loose: bool,
}

impl Core {
    /// The Domain's radius right now (it blooms and withers).
    pub fn domain(&self) -> f32 {
        let t = self.bloom.clamp(0.0, 1.0);
        self.radius * t * t * (3.0 - 2.0 * t)
    }

    /// Is `p` inside the (grown) Domain of a Core at `at`?
    pub fn holds(&self, at: Vec3, p: Vec3) -> bool {
        self.seated && at.distance(p) <= self.domain()
    }
}

/// Kinds of creature the Core can absorb (and, once imprinted, spawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Slime,
    Wolf,
    Bat,
    Goblin,
    Human,
}

impl Species {
    pub const ALL: [Species; 5] = [Species::Slime, Species::Wolf, Species::Bat, Species::Goblin, Species::Human];

    pub fn name(self) -> &'static str {
        match self {
            Species::Slime => "Slime",
            Species::Wolf => "Wolf",
            Species::Bat => "Bat",
            Species::Goblin => "Goblin",
            Species::Human => "Human",
        }
    }

    /// Absorbed this many, the Core has its imprint.
    pub fn imprint_after(self) -> u32 {
        match self {
            Species::Slime => 5,
            Species::Wolf => 4,
            Species::Bat => 6,
            Species::Goblin => 5,
            Species::Human => 5,
        }
    }

    /// Essence to grow one as a mob.
    pub fn cost(self) -> f32 {
        match self {
            Species::Slime => 10.0,
            Species::Wolf => 18.0,
            Species::Bat => 8.0,
            Species::Goblin => 25.0,
            Species::Human => 40.0,
        }
    }

    /// Can the Core grow it yet? (Humans: not yet.)
    pub fn growable(self) -> bool {
        self != Species::Human
    }

    /// What a beast of this kind is (None: one the Core can't grow, from
    /// the survivors' valley).
    pub fn of_beast(kind: crate::beast::BeastKind) -> Option<Species> {
        match kind {
            crate::beast::BeastKind::Wolf => Some(Species::Wolf),
            crate::beast::BeastKind::Bat => Some(Species::Bat),
            crate::beast::BeastKind::Rat | crate::beast::BeastKind::Boar | crate::beast::BeastKind::Toad => None,
        }
    }
}

/// Share of a mob's cost that comes back to the Core when it dies.
pub const REFUND: f32 = 0.75;
/// Seconds before a fallen mob grows again.
pub const REGROW_TIME: f32 = 10.0;
/// The size of a mob slime.
pub const MOB_SLIME_SIZE: f32 = 0.9;

/// One of the Core's creatures (it fights for the Core).
#[derive(Component, Clone, Copy, Debug)]
pub struct Mob {
    pub species: Species,
}

/// One place in the Core's brood: a mob alive, or one growing back.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub species: Species,
    /// The mob, while it lives.
    pub mob: Option<Entity>,
    /// Seconds until it can grow back (once it has fallen).
    pub regrow: f32,
    /// Its respawn point: where it regrows and guards round (set beside
    /// the Core when it first grows).
    pub post: Option<Vec3>,
    /// The point is picked up into the Core's inventory: the mob lives on,
    /// but won't regrow until the point is set down again.
    pub stored: bool,
    /// Its Essence has been spent (a fallen mob's must be paid again).
    pub paid: bool,
}

/// The Core's mobs, alive and fallen.
#[derive(Resource, Clone, Debug, Default)]
pub struct Brood {
    pub places: Vec<Place>,
}

impl Brood {
    /// (alive, growing back) of a species.
    pub fn count(&self, s: Species) -> (usize, usize) {
        let mine = self.places.iter().filter(|p| p.species == s);
        let alive = mine.clone().filter(|p| p.mob.is_some()).count();
        let growing = mine.filter(|p| p.mob.is_none() && !p.stored).count();
        (alive, growing)
    }

    /// How many of a species' respawn points the Core holds.
    pub fn stored(&self, s: Species) -> usize {
        self.places.iter().filter(|p| p.species == s && p.stored).count()
    }
}

/// Pick place `i`'s respawn point up into the Core's inventory. Its mob
/// lives on, but won't regrow while the point is held. True if there was
/// a point there to take.
pub fn stash(brood: &mut Brood, i: usize) -> bool {
    let Some(place) = brood.places.get_mut(i).filter(|p| !p.stored && p.post.is_some()) else { return false };
    place.stored = true;
    true
}

/// Set a held respawn point of `species` down at `at`: its mob (alive)
/// guards there from now on, or (fallen) regrows there.
pub fn post(brood: &mut Brood, species: Species, at: Vec3) -> bool {
    let Some(place) = brood.places.iter_mut().find(|p| p.species == species && p.stored) else { return false };
    place.stored = false;
    place.post = Some(at);
    true
}

/// Grow a new mob of `species` (if it's imprinted, the Core is seated and
/// there's the Essence): it takes a place in the brood and appears at the
/// Core next frame. True if it's growing.
pub fn grow(species: Species, core: &Core, essence: &mut Essence, brood: &mut Brood) -> bool {
    let l = essence.of(species);
    if !core.seated || !species.growable() || !l.imprinted(species) || l.essence < species.cost() {
        return false;
    }
    brood.places.push(Place { species, mob: None, regrow: 0.0, post: None, stored: false, paid: false });
    true
}

/// What the Core has absorbed of one species.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lore {
    /// Spendable essence (on spawning this species).
    pub essence: f32,
    /// How many it has absorbed, ever.
    pub absorbed: u32,
}

impl Lore {
    pub fn imprinted(&self, s: Species) -> bool {
        self.absorbed >= s.imprint_after()
    }
}

/// Everything the Core has absorbed, by species.
#[derive(Resource, Clone, Debug, Default)]
pub struct Essence {
    pub lore: Vec<(Species, Lore)>,
}

impl Essence {
    pub fn of(&self, s: Species) -> Lore {
        self.lore.iter().find(|(k, _)| *k == s).map_or_else(Lore::default, |(_, l)| *l)
    }

    /// Spend `n` of a species' Essence (all or nothing).
    pub fn spend(&mut self, s: Species, n: f32) -> bool {
        match self.lore.iter_mut().find(|(k, _)| *k == s) {
            Some((_, l)) if l.essence >= n => {
                l.essence -= n;
                true
            }
            _ => false,
        }
    }

    /// Give Essence back (a fallen mob's refund): not a new absorption.
    pub fn refund(&mut self, s: Species, n: f32) {
        if let Some((_, l)) = self.lore.iter_mut().find(|(k, _)| *k == s) {
            l.essence += n;
        }
    }

    pub fn absorb(&mut self, s: Species, essence: f32) {
        let k = match self.lore.iter().position(|(k, _)| *k == s) {
            Some(k) => k,
            None => {
                self.lore.push((s, Lore::default()));
                self.lore.len() - 1
            }
        };
        self.lore[k].1.essence += essence;
        self.lore[k].1.absorbed += 1;
    }
}

/// The Core took in a death.
#[derive(Message, Clone, Copy, Debug)]
pub struct Absorbed {
    pub species: Species,
    pub essence: f32,
    /// Where it died.
    pub at: Vec3,
    /// This one completed the species' imprint.
    pub imprinted: bool,
}

/// The Core's health ran out.
#[derive(Message, Clone, Copy, Debug)]
pub struct CoreShattered;

/// The Core's own view: a free camera inside its Domain.
#[derive(Resource, Clone, Debug, Default)]
pub struct Overseer {
    pub active: bool,
    pub at: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// The Avatar's view to go back to (was it third person?).
    third_person: bool,
}

/// Overseer flying speed (m/s; Shift: faster).
const OVERSEE_SPEED: f32 = 9.0;

/// Leave the Avatar for the Core's view (`on`), or go back. Only a seated
/// Core can oversee. The view starts from just above and behind the Avatar
/// (or over the Core if the Avatar is outside the Domain), looking its way.
pub fn oversee(on: bool, overseer: &mut Overseer, core: &Core, core_at: Vec3, fp: &mut FirstPerson, feet: Vec3) -> bool {
    if on == overseer.active || (on && !core.seated) {
        return false;
    }
    overseer.active = on;
    fp.idle = on;
    if on {
        overseer.third_person = fp.third_person;
        // (Show the Avatar's whole body from out here.)
        fp.third_person = true;
        let eye = feet + Vec3::Y * fp.eye_height();
        let back = Quat::from_rotation_y(fp.yaw) * Vec3::new(0.0, 1.5, 3.5);
        overseer.at = if core.holds(core_at, eye) { eye + back } else { core_at + Vec3::new(0.0, 4.0, 6.0) };
        overseer.yaw = fp.yaw;
        overseer.pitch = fp.pitch.min(-0.25);
    } else {
        fp.third_person = overseer.third_person;
    }
    true
}

/// Fly the overseer camera (mouse to look, WASD / Space / Ctrl to move),
/// held inside the Domain. If the Core stops being seated, back to the
/// Avatar.
#[allow(clippy::too_many_arguments)]
fn overseer_view(
    time: Res<Time>,
    motion: Res<AccumulatedMouseMotion>,
    keys: Res<ButtonInput<KeyCode>>,
    cursors: Query<&CursorOptions>,
    mut overseer: ResMut<Overseer>,
    cores: Query<(&Core, &Transform), Without<FirstPerson>>,
    mut players: Query<(&mut FirstPerson, &Transform, &Children)>,
    mut cams: Query<&mut Transform, (With<FirstPersonCamera>, Without<FirstPerson>, Without<Core>)>,
) {
    if !overseer.active {
        return;
    }
    let (Ok((core, ctf)), Ok((mut fp, body, children))) = (cores.single(), players.single_mut()) else { return };
    if !core.seated {
        oversee(false, &mut overseer, core, ctf.translation, &mut fp, body.translation);
        return;
    }
    let dt = time.delta_secs().min(0.05);
    if cursor_locked(&cursors) {
        let k = fp.tuning.mouse_sensitivity;
        overseer.yaw -= motion.delta.x * k;
        overseer.pitch = (overseer.pitch - motion.delta.y * k).clamp(-1.54, 1.54);
    }
    let rot = Quat::from_euler(EulerRot::YXZ, overseer.yaw, overseer.pitch, 0.0);
    let axis = |pos: KeyCode, neg: KeyCode| keys.pressed(pos) as i32 as f32 - keys.pressed(neg) as i32 as f32;
    let fly = rot * Vec3::new(axis(KeyCode::KeyD, KeyCode::KeyA), 0.0, -axis(KeyCode::KeyW, KeyCode::KeyS)) + Vec3::Y * axis(KeyCode::Space, KeyCode::ControlLeft);
    let fast = if keys.pressed(KeyCode::ShiftLeft) { 2.5 } else { 1.0 };
    overseer.at += fly.normalize_or_zero() * OVERSEE_SPEED * fast * dt;
    // Held inside the Domain.
    let r = core.domain().max(1.0);
    let off = overseer.at - ctf.translation;
    if off.length() > r {
        overseer.at = ctf.translation + off * (r / off.length());
    }
    // The camera is the Avatar's child: place it there in the Avatar's frame.
    let world = Transform::from_translation(overseer.at).with_rotation(rot);
    let local = Transform::from_matrix(body.to_matrix().inverse() * world.to_matrix());
    for child in children.iter() {
        if let Ok(mut cam) = cams.get_mut(child) {
            *cam = local;
        }
    }
}

/// One of the white motes filling the Domain: a point in the unit ball it
/// drifts around.
#[derive(Component, Clone, Copy, Debug)]
pub struct Mote {
    /// Where it sits in the unit ball (it turns about the Core's axis).
    pub at: Vec3,
    /// Turning speed (rad/s), bob and twinkle phase, size.
    pub spin: f32,
    pub phase: f32,
    pub size: f32,
    /// Drifts in toward the Core (else hangs on the edge).
    pub inward: bool,
}

/// A wisp of essence flying from a death to the Core.
#[derive(Component, Clone, Copy, Debug)]
pub struct Wisp {
    pub from: Vec3,
    /// Seconds in, and how long the flight takes.
    pub t: f32,
    pub time: f32,
    /// Sideways bow of its path.
    pub bow: Vec3,
}

#[derive(Resource, Clone)]
pub struct DungeonAssets {
    pub mote_mesh: Handle<Mesh>,
    pub mote: Handle<StandardMaterial>,
    pub wisp: Handle<StandardMaterial>,
}

pub struct DungeonPlugin;

impl Plugin for DungeonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Essence>()
            .init_resource::<Brood>()
            .init_resource::<Overseer>()
            .add_systems(Update, overseer_view.after(crate::player::PlayerSet))
            .add_message::<Absorbed>()
            .add_message::<CoreShattered>()
            .add_systems(Startup, spawn_core)
            .add_systems(Update, (carry, bloom, wither, float_core, drift_motes, fly_wisps, regrow).chain())
            .add_systems(PostUpdate, (fallen_mobs, absorb, bitten_through).chain().after(DamageSet).before(crate::human::fall_apart).before(crate::slime::burst_dead).before(crate::beast::beasts_die));
    }
}

/// The Core and its motes. It starts carried (the game puts `Item::Core`
/// in the player's inventory).
fn spawn_core(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let crystal = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.95, 1.0),
        emissive: LinearRgba::rgb(2.0, 4.5, 6.0),
        perceptual_roughness: 0.2,
        ..default()
    });
    let core = commands
        .spawn((
            Name::new("core"),
            Core { seated: false, radius: DOMAIN_RADIUS, bloom: 0.0, seat: Vec3::ZERO, taken: None, loose: false },
            Health::full(CORE_HEALTH),
            // Something to strike at (for goblins: never your own blows).
            crate::combat::Hittable { radius: 0.35, height: 0.0 },
            Mesh3d(meshes.add(crystal_mesh())),
            MeshMaterial3d(crystal),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ))
        .with_children(|c| {
            c.spawn((PointLight { color: Color::srgb(0.7, 0.9, 1.0), intensity: 60_000.0, range: 12.0, ..default() }, Transform::default()));
        })
        .id();
    let _ = core;
    // Brighter than white, so they glow against a bright sky.
    let mote = materials.add(StandardMaterial { base_color: Color::linear_rgb(4.0, 4.0, 4.2), unlit: true, ..default() });
    let wisp = materials.add(StandardMaterial { base_color: Color::linear_rgb(2.5, 4.0, 5.0), unlit: true, ..default() });
    let mote_mesh = meshes.add(Mesh::from(Sphere::new(1.0).mesh().ico(0).unwrap()));
    let mut rng = Rng(0x5eed_c0de);
    for i in 0..MOTES {
        // Half hang on its edge so the boundary reads; half drift in.
        let dir = loop {
            let v = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            if v.length_squared() <= 1.0 && v.length_squared() > 1e-4 {
                break v.normalize();
            }
        };
        let r = if i % 2 == 0 { rng.range(0.95, 1.0) } else { rng.f().cbrt() };
        let m = Mote { at: dir * r, spin: rng.range(0.04, 0.12) * if rng.f() < 0.5 { -1.0 } else { 1.0 }, phase: rng.range(0.0, std::f32::consts::TAU), size: rng.range(0.045, 0.085), inward: i % 2 == 1 };
        commands.spawn((m, Mesh3d(mote_mesh.clone()), MeshMaterial3d(mote.clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden, NotShadowCaster));
    }
    commands.insert_resource(DungeonAssets { mote_mesh, mote, wisp });
}

/// A faceted crystal: two long pyramids base to base, six-sided.
pub fn crystal_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let (top, bottom) = (Vec3::Y * 0.6, Vec3::Y * -0.42);
    let ring: Vec<Vec3> = (0..6).map(|k| {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        Vec3::new(a.cos() * 0.24, if k % 2 == 0 { 0.04 } else { -0.04 }, a.sin() * 0.24)
    }).collect();
    let white = Color::WHITE;
    for k in 0..6 {
        let (a, c) = (ring[k], ring[(k + 1) % 6]);
        b.tri(a, c, top, Vec3::ZERO, white);
        b.tri(c, a, bottom, Vec3::ZERO, white);
    }
    b.build()
}

/// Seat the Core at `ground` (taking it out of whoever carried it): it
/// hovers there and grows its Domain.
pub fn seat(core: &mut Core, tf: &mut Transform, ground: Vec3) {
    core.seated = true;
    core.loose = false;
    core.taken = None;
    core.seat = ground;
    tf.translation = ground + Vec3::Y * HOVER;
}

/// Pull the Core's roots up (it goes into an inventory): the Domain withers.
pub fn pick_up(core: &mut Core) {
    core.seated = false;
    core.loose = false;
    core.taken = None;
}

/// A carried Core rides with its holder (hidden); a taken one is held
/// high over the thief's head; a loose one lies where it fell.
fn carry(mut cores: Query<(&Core, &mut Transform, &mut Visibility)>, holders: Query<(&Inventory, &GlobalTransform)>, thieves: Query<&GlobalTransform, Without<Core>>) {
    for (core, mut tf, mut vis) in &mut cores {
        if core.seated {
            *vis = Visibility::Inherited;
            continue;
        }
        if let Some(at) = core.taken.and_then(|t| thieves.get(t).ok()) {
            *vis = Visibility::Inherited;
            tf.translation = at.translation() + Vec3::Y * 2.3;
            continue;
        }
        if core.loose {
            *vis = Visibility::Inherited;
            tf.translation = core.seat + Vec3::Y * 0.45;
            continue;
        }
        *vis = Visibility::Hidden;
        if let Some((_, at)) = holders.iter().find(|(inv, _)| inv.count(Item::Core) > 0) {
            tf.translation = at.translation() + Vec3::Y * 1.0;
        }
    }
}

/// Seated, the Domain blooms out; carried, it withers.
fn bloom(time: Res<Time>, mut cores: Query<&mut Core>) {
    let dt = time.delta_secs() / BLOOM_TIME;
    for mut core in &mut cores {
        core.bloom = (core.bloom + if core.seated { dt } else { -dt }).clamp(0.0, 1.0);
    }
}

/// Carried, the Core drains; seated, it heals. At zero it shatters (once).
fn wither(time: Res<Time>, mut cores: Query<(&Core, &mut Health)>, mut shattered: MessageWriter<CoreShattered>) {
    let dt = time.delta_secs();
    for (core, mut h) in &mut cores {
        if !h.alive() {
            continue;
        }
        if core.seated {
            h.current = (h.current + HEAL * dt).min(h.max);
        } else {
            h.current = (h.current - DRAIN * dt).max(0.0);
            if !h.alive() {
                shattered.write(CoreShattered);
            }
        }
    }
}

/// A seated Core turns slowly and bobs.
fn float_core(time: Res<Time>, mut cores: Query<(&Core, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (core, mut tf) in &mut cores {
        if core.seated {
            tf.translation = core.seat + Vec3::Y * (HOVER + 0.08 * (t * 1.3).sin());
            tf.rotation = Quat::from_rotation_y(t * 0.6);
        }
    }
}

/// The motes drift round the Core inside its Domain, twinkling; they
/// bloom out with it and shrink away as it withers.
fn drift_motes(time: Res<Time>, cores: Query<(&Core, &Transform), Without<Mote>>, mut motes: Query<(&Mote, &mut Transform, &mut Visibility)>) {
    let Some((core, ctf)) = cores.iter().next() else { return };
    let r = core.domain();
    let show = r > 0.05;
    let center = core.seat + Vec3::Y * HOVER;
    let t = time.elapsed_secs();
    for (m, mut tf, mut vis) in &mut motes {
        *vis = if show { Visibility::Inherited } else { Visibility::Hidden };
        if !show {
            continue;
        }
        let turn = Quat::from_rotation_y(t * m.spin + m.phase);
        let bob = Vec3::Y * 0.06 * (t * 0.7 + m.phase * 3.0).sin();
        // Inward motes slide from the edge to the Core and start again
        // (so they crowd round it), shrinking away as they arrive.
        let (at, fade) = if m.inward {
            let u = 1.0 - (m.phase / std::f32::consts::TAU + t * MOTE_FLOW / r.max(1.0)).fract();
            (m.at.normalize_or(Vec3::Y) * u, (u / 0.15).min(1.0))
        } else {
            (m.at, 1.0)
        };
        tf.translation = center + turn * at * r + bob;
        let twinkle = 0.55 + 0.45 * (t * 2.3 + m.phase * 5.0).sin().abs();
        tf.scale = Vec3::splat(m.size * twinkle * core.bloom.min(1.0) * fade);
        let _ = ctf;
    }
}

/// Deaths in the Domain (or the Avatar's Aura) flow into the Core.
#[allow(clippy::too_many_arguments)]
fn absorb(
    mut commands: Commands,
    mut died: MessageReader<Died>,
    cores: Query<(&Core, &Transform)>,
    avatars: Query<&GlobalTransform, With<FirstPerson>>,
    slimes: Query<&Slime, Without<Mob>>,
    humans: Query<(), (With<Human>, Without<Mob>)>,
    goblins: Query<(), (With<crate::goblin::Goblin>, Without<Mob>)>,
    beasts: Query<&crate::beast::Beast, Without<Mob>>,
    mut essence: ResMut<Essence>,
    mut absorbed: MessageWriter<Absorbed>,
    assets: Option<Res<DungeonAssets>>,
) {
    let Some((core, ctf)) = cores.iter().next() else { return };
    let aura = avatars.iter().next().map(|a| a.translation());
    for d in died.read() {
        let (species, worth) = if let Ok(s) = slimes.get(d.entity) {
            (Species::Slime, 10.0 * s.size)
        } else if goblins.get(d.entity).is_ok() {
            (Species::Goblin, 16.0)
        } else if let Ok(b) = beasts.get(d.entity) {
            let Some(s) = Species::of_beast(b.kind) else { continue };
            (s, if s == Species::Wolf { 15.0 * b.size } else { 6.0 })
        } else if humans.get(d.entity).is_ok() {
            (Species::Human, 20.0)
        } else {
            continue;
        };
        let near_avatar = aura.is_some_and(|a| a.distance(d.at) <= AURA_RADIUS);
        if !core.holds(ctf.translation, d.at) && !near_avatar {
            continue;
        }
        let was = essence.of(species).imprinted(species);
        essence.absorb(species, worth);
        let imprinted = !was && essence.of(species).imprinted(species);
        absorbed.write(Absorbed { species, essence: worth, at: d.at, imprinted });
        if let Some(assets) = &assets {
            let mut rng = Rng((d.at.x * 131.0 + d.at.z * 71.0) as u32 | 1);
            for _ in 0..(6.0 + worth * 0.6) as usize {
                let from = d.at + Vec3::new(rng.range(-0.3, 0.3), rng.range(0.3, 1.2), rng.range(-0.3, 0.3));
                let bow = Vec3::new(rng.range(-1.0, 1.0), rng.range(0.2, 1.0), rng.range(-1.0, 1.0)) * 1.5;
                commands.spawn((
                    Wisp { from, t: -rng.range(0.0, 0.4), time: rng.range(0.9, 1.5), bow },
                    Mesh3d(assets.mote_mesh.clone()),
                    MeshMaterial3d(assets.wisp.clone()),
                    Transform::from_translation(from).with_scale(Vec3::ZERO),
                    NotShadowCaster,
                ));
            }
        }
    }
}

/// Bitten to nothing: the Core shatters.
fn bitten_through(mut died: MessageReader<Died>, cores: Query<(), With<Core>>, mut shattered: MessageWriter<CoreShattered>) {
    for d in died.read() {
        if cores.get(d.entity).is_ok() {
            shattered.write(CoreShattered);
        }
    }
}

/// A mob fell: most of its cost comes back, and its place waits to grow
/// it again.
fn fallen_mobs(mut died: MessageReader<Died>, mobs: Query<&Mob>, mut brood: ResMut<Brood>, mut essence: ResMut<Essence>) {
    for d in died.read() {
        let Ok(mob) = mobs.get(d.entity) else { continue };
        if let Some(place) = brood.places.iter_mut().find(|p| p.mob == Some(d.entity)) {
            place.mob = None;
            place.regrow = REGROW_TIME;
            place.paid = false;
            essence.refund(mob.species, mob.species.cost() * REFUND);
        }
    }
}

/// Places without a mob grow one at the seated Core once their wait is
/// over and the Essence is there.
#[allow(clippy::too_many_arguments)]
fn regrow(
    mut commands: Commands,
    time: Res<Time>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut brood: ResMut<Brood>,
    mut essence: ResMut<Essence>,
    cores: Query<(&Core, &Transform)>,
    mut guards: Query<&mut crate::creature::Creature, With<Mob>>,
    mut fliers: Query<&mut crate::beast::Beast, (With<Mob>, Without<crate::creature::Creature>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    slimes: Option<Res<SlimeAssets>>,
    beasts: Option<Res<crate::beast::BeastAssets>>,
    humans: Option<Res<crate::human::HumanAssets>>,
    mut n: Local<u32>,
) {
    let (Some((core, ctf)), Some(slimes), Some(beasts)) = (cores.iter().next(), slimes, beasts) else { return };
    let dt = time.delta_secs();
    for place in &mut brood.places {
        // A living mob guards round its point (wherever that's been moved).
        if let Some(mob) = place.mob {
            if let (Some(post), Ok(mut c)) = (place.post, guards.get_mut(mob)) {
                if c.home != post {
                    c.home = post;
                    c.wander_radius = 0.0;
                    c.target = None;
                }
            }
            // (A flier hangs about over its point.)
            if let (Some(post), Ok(mut b)) = (place.post, fliers.get_mut(mob)) {
                b.home = post;
            }
            continue;
        }
        if place.stored {
            continue;
        }
        place.regrow = (place.regrow - dt).max(0.0);
        if place.regrow > 0.0 || !core.seated {
            continue;
        }
        if !place.paid {
            if !essence.spend(place.species, place.species.cost()) {
                continue;
            }
            place.paid = true;
        }
        *n += 1;
        // At its point; a new one's is on the ground a little to one side of the Core.
        if place.post.is_none() {
            let a = *n as f32 * 2.399;
            let beside = core.seat + Vec3::new(a.cos(), 0.0, a.sin()) * 1.8;
            let ground = terrain.as_ref().and_then(|t| t.raycast(beside + Vec3::Y * 3.0, Vec3::NEG_Y, 8.0)).map_or(beside, |h| h.point);
            place.post = Some(ground);
        }
        let at = place.post.unwrap_or(core.seat) + Vec3::Y * 0.5;
        let _ = ctf;
        let seed = 7000 + *n;
        let home = place.post.unwrap_or(core.seat);
        let e = match place.species {
            Species::Wolf => {
                let e = crate::beast::spawn_wolf(&mut commands, &mut meshes, &beasts, at, 1.0, seed, true);
                // Waits at its point (it goes back there when there's nothing to hunt).
                let mut c = crate::creature::Creature::new(home, 0.0, 4.2, seed);
                c.pause = 0.5;
                commands.entity(e).insert(c);
                e
            }
            Species::Bat => crate::beast::spawn_bat(&mut commands, &mut meshes, &beasts, home + Vec3::Y * 1.5, 1.4, seed, true),
            Species::Goblin => {
                let Some(humans) = humans.as_ref() else { continue };
                let e = crate::goblin::spawn_goblin(&mut commands, &mut meshes, humans, &beasts.mob_material, at, seed, true);
                let mut c = crate::creature::Creature::new(home, 0.0, 2.7, seed);
                c.pause = 0.5;
                commands.entity(e).insert(c);
                e
            }
            _ => {
                let e = crate::slime::spawn_slime_in(&mut commands, &mut meshes, &slimes, slimes.mob_jelly.clone(), at, MOB_SLIME_SIZE, seed);
                let mut c = crate::creature::Creature::new(home, 0.0, 1.0, seed);
                c.driven = true;
                c.pause = 0.5;
                commands.entity(e).insert(c);
                e
            }
        };
        commands.entity(e).insert(Mob { species: place.species });
        place.mob = Some(e);
    }
}

/// Wisps arc from where something died into the Core (wherever it is now).
fn fly_wisps(mut commands: Commands, time: Res<Time>, cores: Query<&Transform, (With<Core>, Without<Wisp>)>, mut wisps: Query<(Entity, &mut Wisp, &mut Transform)>) {
    let Some(core) = cores.iter().next() else { return };
    let to = core.translation;
    for (e, mut w, mut tf) in &mut wisps {
        w.t += time.delta_secs();
        let u = (w.t / w.time).clamp(0.0, 1.0);
        if u >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        let ease = u * u * (3.0 - 2.0 * u);
        tf.translation = w.from.lerp(to, ease) + w.bow * (4.0 * u * (1.0 - u));
        tf.scale = Vec3::splat(if w.t < 0.0 { 0.0 } else { 0.06 * (1.0 - 0.6 * u) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_domain_blooms_out_when_seated_and_only_then_holds_anything() {
        let mut core = Core { seated: false, radius: 10.0, bloom: 0.0, seat: Vec3::ZERO, taken: None, loose: false };
        assert!(!core.holds(Vec3::ZERO, Vec3::X));
        core.seated = true;
        assert!(!core.holds(Vec3::ZERO, Vec3::X), "no Domain until it has bloomed");
        core.bloom = 1.0;
        assert!(core.holds(Vec3::ZERO, Vec3::X * 9.9) && !core.holds(Vec3::ZERO, Vec3::X * 10.1));
        core.seated = false;
        assert!(!core.holds(Vec3::ZERO, Vec3::X), "carried: no Domain");
    }

    #[test]
    fn absorbing_enough_of_a_species_imprints_it() {
        let mut e = Essence::default();
        for k in 0..Species::Slime.imprint_after() {
            assert!(!e.of(Species::Slime).imprinted(Species::Slime), "after {k}");
            e.absorb(Species::Slime, 8.0);
        }
        assert!(e.of(Species::Slime).imprinted(Species::Slime));
        assert_eq!(e.of(Species::Slime).essence, 8.0 * Species::Slime.imprint_after() as f32);
        assert_eq!(e.of(Species::Human).absorbed, 0);
    }

    #[test]
    fn growing_a_mob_needs_its_imprint_a_seated_core_and_the_essence() {
        let mut core = Core { seated: true, radius: 10.0, bloom: 1.0, seat: Vec3::ZERO, taken: None, loose: false };
        let (mut e, mut brood) = (Essence::default(), Brood::default());
        for _ in 0..Species::Slime.imprint_after() - 1 {
            e.absorb(Species::Slime, 10.0);
        }
        assert!(!grow(Species::Slime, &core, &mut e, &mut brood), "not imprinted yet");
        e.absorb(Species::Slime, 10.0);
        core.seated = false;
        assert!(!grow(Species::Slime, &core, &mut e, &mut brood), "carried: no mobs");
        core.seated = true;
        assert!(grow(Species::Slime, &core, &mut e, &mut brood));
        assert_eq!(brood.count(Species::Slime), (0, 1), "growing at the Core");
        assert!(!grow(Species::Human, &core, &mut e, &mut brood));
    }

    #[test]
    fn a_held_respawn_point_keeps_its_mob_alive_but_not_coming_back() {
        let mob = Entity::from_raw_u32(7).unwrap();
        let mut brood = Brood { places: vec![Place { species: Species::Slime, mob: Some(mob), regrow: 0.0, post: Some(Vec3::Z), stored: false, paid: true }] };
        assert!(!stash(&mut brood, 3), "no such point");
        assert!(stash(&mut brood, 0));
        assert!(!stash(&mut brood, 0), "already held");
        assert_eq!(brood.places[0].mob, Some(mob), "the mob lives on");
        assert_eq!((brood.stored(Species::Slime), brood.count(Species::Slime)), (1, (1, 0)));
        // It falls while the point is held: it won't be growing back.
        brood.places[0].mob = None;
        assert_eq!(brood.count(Species::Slime), (0, 0));
        assert!(!post(&mut brood, Species::Human, Vec3::X));
        assert!(post(&mut brood, Species::Slime, Vec3::X));
        let p = brood.places[0];
        assert!(!p.stored && p.post == Some(Vec3::X), "regrows at its new point");
        assert_eq!(brood.count(Species::Slime), (0, 1));
    }

    #[test]
    fn nothing_is_built_right_up_against_the_core() {
        use crate::query::Shape;
        let core = Core { seated: true, radius: 10.0, bloom: 1.0, seat: Vec3::ZERO, taken: None, loose: false };
        let at = Vec3::Y * HOVER;
        let block = |x: f32| Shape::Box { center: at + Vec3::X * x, half: Vec3::splat(0.5), rotation: Quat::IDENTITY };
        assert!(crowds(&core, at, &block(0.8)), "a block over the Core");
        assert!(!crowds(&core, at, &block(2.2)), "a wall beside it is fine");
        assert!(!crowds(&Core { seated: false, ..core.clone() }, at, &block(0.8)), "carried: build anywhere");
    }

    #[test]
    fn only_a_seated_core_oversees_and_the_avatar_idles_meanwhile() {
        let mut core = Core { seated: false, radius: 10.0, bloom: 1.0, seat: Vec3::ZERO, taken: None, loose: false };
        let (mut o, mut fp) = (Overseer::default(), FirstPerson::default());
        assert!(!oversee(true, &mut o, &core, Vec3::Y, &mut fp, Vec3::X), "carried: nothing to oversee");
        core.seated = true;
        assert!(oversee(true, &mut o, &core, Vec3::Y, &mut fp, Vec3::X));
        assert!(o.active && fp.idle && fp.third_person);
        assert!(core.holds(Vec3::Y, o.at), "starts inside the Domain");
        assert!(oversee(false, &mut o, &core, Vec3::Y, &mut fp, Vec3::X));
        assert!(!o.active && !fp.idle && !fp.third_person, "back as it was");
    }

    /// A world with the dungeon running, a Core and a (carried / seated) player.
    fn world(seated: bool) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), bevy::transform::TransformPlugin, bevy::input::InputPlugin))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_message::<Died>()
            .add_plugins(DungeonPlugin);
        let mut inv = Inventory::default();
        if !seated {
            inv.add(Item::Core, 1);
        }
        app.world_mut().spawn((inv, Transform::from_xyz(30.0, 0.0, 0.0), FirstPerson::default()));
        app.update();
        let core = app.world_mut().query_filtered::<Entity, With<Core>>().single(app.world()).unwrap();
        if seated {
            let mut e = app.world_mut().entity_mut(core);
            let mut tf = *e.get::<Transform>().unwrap();
            let mut c = e.get::<Core>().unwrap().clone();
            seat(&mut c, &mut tf, Vec3::ZERO);
            c.bloom = 1.0;
            e.insert((c, tf));
        }
        (app, core)
    }

    #[test]
    fn a_carried_core_drains_and_a_seated_one_heals() {
        for seated in [false, true] {
            let (mut app, core) = world(seated);
            app.world_mut().get_mut::<Health>(core).unwrap().current = 50.0;
            for _ in 0..5 {
                std::thread::sleep(std::time::Duration::from_millis(20));
                app.update();
            }
            let h = app.world().get::<Health>(core).unwrap().current;
            assert!(if seated { h > 50.0 } else { h < 50.0 }, "seated {seated}: {h}");
        }
    }

    #[test]
    fn deaths_inside_the_domain_or_the_aura_are_absorbed_and_others_are_not() {
        let (mut app, _) = world(true);
        let blow = |entity, at| Died { entity, at, hit: crate::combat::CombatHit { target: entity, dir: Vec3::X, point: at, from: at, damage: 1.0, crit: false, technique: false, by: None } };
        let slime = |app: &mut App| app.world_mut().spawn(Slime::bare(1.0)).id();
        // In the Domain (radius 14 round the origin), far outside it, and
        // next to the player (at x 30: its Aura).
        for at in [Vec3::new(5.0, 0.0, 0.0), Vec3::new(-60.0, 0.0, 0.0), Vec3::new(28.0, 0.0, 0.0)] {
            let e = slime(&mut app);
            app.world_mut().write_message(blow(e, at));
        }
        app.update();
        assert_eq!(app.world().resource::<Essence>().of(Species::Slime).absorbed, 2);
    }

    #[test]
    fn a_fallen_mob_gives_most_of_its_cost_back_and_grows_again() {
        let (mut app, _) = world(true);
        app.world_mut().insert_resource(SlimeAssets { jelly: Handle::default(), mob_jelly: Handle::default(), core: Handle::default() });
        app.world_mut().insert_resource(crate::beast::BeastAssets { material: Handle::default(), mob_material: Handle::default(), spit_mesh: Handle::default(), spit_material: Handle::default() });
        {
            let mut e = app.world_mut().resource_mut::<Essence>();
            for _ in 0..Species::Slime.imprint_after() {
                e.absorb(Species::Slime, 4.0);
            }
        }
        // 20 essence: one slime (10).
        let core = app.world_mut().query::<&Core>().single(app.world()).unwrap().clone();
        let world = app.world_mut();
        world.resource_scope(|world, mut brood: Mut<Brood>| {
            let mut e = world.resource_mut::<Essence>();
            assert!(grow(Species::Slime, &core, &mut e, &mut brood));
        });
        app.update();
        let mob = app.world().resource::<Brood>().places[0].mob.expect("grown at the Core");
        assert!(app.world().get::<Mob>(mob).is_some());
        assert_eq!(app.world().resource::<Essence>().of(Species::Slime).essence, 10.0);
        // It falls (inside the Domain): 7.5 back, not absorbed as a kill.
        let at = Vec3::new(2.0, 0.0, 0.0);
        app.world_mut().write_message(Died { entity: mob, at, hit: crate::combat::CombatHit { target: mob, dir: Vec3::X, point: at, from: at, damage: 1.0, crit: false, technique: false, by: None } });
        app.update();
        let e = app.world().resource::<Essence>().of(Species::Slime);
        assert_eq!((e.essence, e.absorbed), (10.0 + 10.0 * REFUND, Species::Slime.imprint_after()));
        let place = app.world().resource::<Brood>().places[0];
        assert!(place.mob.is_none() && place.regrow > 0.0, "waiting to grow back");
    }
}
