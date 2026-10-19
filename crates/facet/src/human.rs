//! Low-poly humans: procedurally built from faceted parts (no art assets),
//! jointed as a small hierarchy, animated with a walk cycle that blends to
//! idle. Facets are 5-10 cm, finer than the terrain, same flat-shaded style.
//!
//! One style: athletic "heroic" proportions with modeled muscle groups
//! (`MeshBuilder::limb` tubes for soft forms, `MeshBuilder::band` solids for
//! hard ones), and headgear instead of a face ([`Headgear`]).
//!
//! Rig (model faces -Z, feet at the root's origin):
//!   root ─ pelvis ─┬─ torso ─┬─ head
//!                  │         ├─ shoulder L/R ─ elbow L/R
//!                  └─ hip L/R ─ knee L/R

use bevy::prelude::*;

use crate::armed::Armed;
use crate::combat::{CombatHit, Grade, Hittable, WeaponKind, fist_pose, weapon_pose};
use crate::debris::Burst;
use crate::stats::{DamageSet, Died, Health, Stats};
use crate::creature::{Creature, CreatureSet};
use crate::lowpoly::{Bulge, MeshBuilder, Rng, Tube};

/// What covers a human's head. The default looks hide the face
/// entirely; `Face` keeps the sculpted face for reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Headgear {
    /// Bare head with the sculpted face.
    Face,
    /// A faceted steel great helm: eye slit, front ridge, breathing holes.
    #[default]
    KnightHelm,
    /// A woven straw rice hat over a head shrouded in drifting black fog.
    RiceHat,
    /// No hat: a goblin's bald, knobbly head, with huge ears.
    Goblin,
    /// A lizard's head: long toothy snout, slit-eyed, horned and crested.
    Lizard,
}

impl Headgear {
    pub const ALL: [Headgear; 5] = [Headgear::Face, Headgear::KnightHelm, Headgear::RiceHat, Headgear::Goblin, Headgear::Lizard];

    pub fn name(self) -> &'static str {
        match self {
            Headgear::Face => "face",
            Headgear::KnightHelm => "helm",
            Headgear::RiceHat => "ricehat",
            Headgear::Goblin => "goblin",
            Headgear::Lizard => "lizard",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|h| h.name() == name)
    }
}

/// How a human looks; pick with [`HumanLook::random`] or set by hand.
#[derive(Clone, Copy, Debug)]
pub struct HumanLook {
    pub skin: Color,
    pub hair: Color,
    pub shirt: Color,
    pub pants: Color,
    pub boots: Color,
    pub eyes: Color,
    /// Head covering.
    pub headgear: Headgear,
    /// Body proportions.
    pub build: Build,
    /// Overall scale (1.0 = the style's normal size).
    pub height: f32,
}

/// Body proportions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Build {
    #[default]
    Human,
    /// Short thick legs, a big round chest and belly, long arms.
    Goblin,
    /// Lizardfolk: a human's frame, scaled all over (a pale belly plate,
    /// spines down the back), clawed hands and feet, and a long tail.
    Lizard,
}

impl Build {
    fn rig(self) -> Rig {
        match self {
            Build::Human => RIG,
            Build::Goblin => GOBLIN_RIG,
            Build::Lizard => RIG,
        }
    }

    /// The eye an armed body of this build wields from (model space).
    pub fn eye(self) -> Vec3 {
        let r = self.rig();
        // (The goblin head is bigger: its eye sits higher up it.)
        let eye_up = if self == Build::Goblin { 0.21 } else { 0.12 };
        Vec3::new(0.0, r.hip_height + r.torso_at + r.head_at + eye_up, -0.06)
    }
}

impl HumanLook {
    pub fn random(rng: &mut Rng) -> Self {
        let skin = rng.pick(&[(0.96, 0.80, 0.67), (0.89, 0.68, 0.52), (0.72, 0.50, 0.35), (0.50, 0.34, 0.24)]);
        let hair = rng.pick(&[(0.22, 0.15, 0.10), (0.08, 0.07, 0.07), (0.80, 0.65, 0.35), (0.55, 0.25, 0.12), (0.62, 0.62, 0.60)]);
        let shirt = rng.pick(&[(0.25, 0.40, 0.70), (0.68, 0.22, 0.20), (0.30, 0.52, 0.30), (0.78, 0.70, 0.52), (0.88, 0.86, 0.80), (0.50, 0.32, 0.58)]);
        let pants = rng.pick(&[(0.36, 0.26, 0.18), (0.20, 0.24, 0.36), (0.32, 0.32, 0.34), (0.38, 0.40, 0.26)]);
        let boots = rng.pick(&[(0.20, 0.14, 0.10), (0.12, 0.10, 0.09)]);
        let eyes = rng.pick(&[(0.30, 0.20, 0.12), (0.22, 0.42, 0.62), (0.30, 0.48, 0.30), (0.45, 0.32, 0.18)]);
        let c = |(r, g, b): (f32, f32, f32)| Color::srgb(r, g, b);
        Self { skin: c(skin), hair: c(hair), shirt: c(shirt), pants: c(pants), boots: c(boots), eyes: c(eyes), headgear: rng.pick(&[Headgear::KnightHelm, Headgear::RiceHat]), build: Build::Human, height: rng.range(0.92, 1.08) }
    }

    pub fn with_headgear(self, headgear: Headgear) -> Self {
        Self { headgear, ..self }
    }

    /// A lizardfolk: scales all over (`skin`, also on the torso and limbs),
    /// a pale belly (`hair`), dark spines and feet (`boots`), amber eyes.
    pub fn lizard(rng: &mut Rng) -> Self {
        let c = |(r, g, b): (f32, f32, f32)| Color::srgb(r, g, b);
        let scales = c(rng.pick(&[(0.24, 0.46, 0.3), (0.2, 0.42, 0.4), (0.42, 0.46, 0.22), (0.52, 0.3, 0.2)]));
        Self::lizard_in(scales, rng.range(0.95, 1.08))
    }

    /// A lizardfolk with these scales.
    pub fn lizard_in(scales: Color, height: f32) -> Self {
        Self {
            skin: scales,
            hair: Color::srgb(0.86, 0.8, 0.56),
            shirt: scales,
            pants: scales,
            boots: scales.mix(&INK, 0.45),
            eyes: Color::srgb(0.96, 0.72, 0.14),
            headgear: Headgear::Lizard,
            build: Build::Lizard,
            height,
        }
    }

    /// Punchier clothes and hair (skin is left alone).
    fn vivid(self) -> Self {
        // (A lizard's "clothes" are its scales.)
        if self.build == Build::Lizard {
            return self;
        }
        let pop = |c: Color, s: f32, l: f32| {
            let h = Hsla::from(c);
            Color::from(Hsla { saturation: (h.saturation * s).min(1.0), lightness: (h.lightness * l).min(0.9), ..h })
        };
        Self { hair: pop(self.hair, 1.3, 1.05), shirt: pop(self.shirt, 1.45, 1.08), pants: pop(self.pants, 1.3, 1.05), ..self }
    }
}

/// The joints of one human, for the animation system.
#[derive(Component)]
pub struct Human {
    pub phase: f32,
    pelvis: Entity,
    torso: Entity,
    head: Entity,
    shoulders: [Entity; 2],
    elbows: [Entity; 2],
    hips: [Entity; 2],
    knees: [Entity; 2],
    seed: f32,
    rig: Rig,
    /// The upper body knocked about by blows (`debris::Flinch`).
    pub flinch: crate::debris::Flinch,
    /// Footwork: where each foot is (left, right) relative to its place in
    /// the stance, while fighting.
    feet: [Planted; 2],
}

/// A foot during footwork: planted (it holds its spot on the ground while
/// the body moves over it) or stepping to a new spot.
#[derive(Clone, Copy, Debug, Default)]
struct Planted {
    /// Offset from its stance spot (model units, body frame: x right,
    /// y forward).
    offset: Vec2,
    step: Option<FootStep>,
}

#[derive(Clone, Copy, Debug)]
struct FootStep {
    from: Vec2,
    to: Vec2,
    t: f32,
    time: f32,
}

/// A planted foot this far (model units) from its stance spot gets
/// gathered back with a step of its own (one strike's step stays under it).
const GATHER_AT: f32 = 0.38;
const GATHER_TIME: f32 = 0.3;
/// Feet closer than this side to side (model units) are crossing: gather.
const MIN_APART: f32 = 0.16;
/// How high a stepping foot lifts (model units).
const STEP_LIFT: f32 = 0.07;

/// The materials humans draw with (vertex colors carry the look).
#[derive(Resource)]
pub struct HumanAssets {
    pub material: Handle<StandardMaterial>,
    /// Unlit, translucent black for the rice-hat shroud's fog motes.
    pub fog: Handle<StandardMaterial>,
    pub mote: Handle<Mesh>,
    /// Weapons carried by armed humans (the player's viewmodel meshes).
    pub sword: Handle<Mesh>,
    pub spear: Handle<Mesh>,
    /// Wooden ones: branches.
    pub branch_sword: Handle<Mesh>,
    pub branch_spear: Handle<Mesh>,
}

pub struct HumanPlugin;

impl Plugin for HumanPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets)
            .add_systems(Update, (take_hits, flee, drift_shroud, sway_tails))
            .add_systems(PostUpdate, fall_apart.after(DamageSet))
            .add_systems(
            Update,
            (attach_player_body, sync_player_body, animate_humans, crate::armed::think_and_strike, pose_armed, flinch)
                .chain()
                .after(CreatureSet)
                .after(crate::combat::CombatSet)
                .after(crate::player::PlayerSet),
        );
    }
}

fn setup_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>, mut meshes: ResMut<Assets<Mesh>>) {
    let material = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.1, ..default() });
    let fog = materials.add(StandardMaterial { base_color: Color::srgba(0.0, 0.0, 0.0, 0.86), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let mut b = MeshBuilder::new();
    b.blob(Vec3::ZERO, Vec3::ONE, 0.25, 31, Color::WHITE, |_| true);
    let (sword, spear) = (meshes.add(crate::combat::sword_mesh()), meshes.add(crate::combat::spear_mesh()));
    let (branch_sword, branch_spear) = (meshes.add(crate::combat::branch_sword_mesh()), meshes.add(crate::combat::branch_spear_mesh()));
    commands.insert_resource(HumanAssets { material, fog, mote: meshes.add(b.build()), sword, spear, branch_sword, branch_spear });
}

/// One drifting speck of the rice-hat shroud, orbiting the head.
#[derive(Component)]
struct ShroudMote {
    /// Orbit radius (x, z) and height band, head-local.
    orbit: Vec2,
    height: f32,
    phase: f32,
    speed: f32,
    size: f32,
}

/// Motes circle the head, rising and falling, swelling and shrinking.
fn drift_shroud(time: Res<Time>, mut motes: Query<(&ShroudMote, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (m, mut tf) in &mut motes {
        let a = m.phase + t * m.speed;
        let rise = ((t * 0.35 + m.phase * 1.7).fract() - 0.5) * 0.12;
        tf.translation = Vec3::new(a.cos() * m.orbit.x, m.height + rise + 0.012 * (t * 2.3 + m.phase).sin(), a.sin() * m.orbit.y);
        tf.scale = Vec3::splat(m.size * (0.75 + 0.25 * (t * 3.1 + m.phase * 2.0).sin()));
    }
}

/// Walking and running-away speeds (m/s).
const WALK: f32 = 1.4;
const RUN: f32 = 3.4;

/// Running away from whatever hit them, for `left` more seconds.
#[derive(Component)]
pub struct Flee {
    pub from: Vec3,
    pub left: f32,
}

/// A hit shoves the villager and sends them running.
fn take_hits(
    mut commands: Commands,
    mut hits: MessageReader<CombatHit>,
    mut humans: Query<(&mut Creature, &mut Human, &BodyColors, Option<&crate::armed::Armed>, Has<crate::goblin::Goblin>)>,
    mut bursts: MessageWriter<Burst>,
) {
    for hit in hits.read() {
        let Ok((mut c, mut h, colors, armed, goblin)) = humans.get_mut(hit.target) else { continue };
        let push = hit.push_dir();
        // (Goblins are light: they're sent staggering further.)
        c.knock += push * if goblin { 4.5 } else { 2.5 };
        // The blow rocks the upper body, and knocks a few bits off.
        h.flinch.knock(push, hit.damage);
        bursts.write(crate::debris::spray(hit.point - push * 0.15, push, &[colors.shirt, colors.skin, Color::srgb(0.55, 0.1, 0.08)], 7, 0.04));
        // (Raiders and goblins stand their ground.)
        if armed.is_some_and(|a| a.hostile) || goblin {
            continue;
        }
        commands.entity(hit.target).insert(Flee { from: hit.from, left: 4.0 });
    }
}

/// A human's colors from the feet up, for bursting it when it dies.
#[derive(Component, Clone, Copy)]
pub struct BodyColors {
    pub boots: Color,
    pub pants: Color,
    pub shirt: Color,
    pub skin: Color,
}

/// Out of health: the human bursts into particles of its own colors.
pub(crate) fn fall_apart(mut commands: Commands, mut died: MessageReader<Died>, humans: Query<(&Transform, &Hittable, &BodyColors), With<Human>>, mut bursts: MessageWriter<Burst>) {
    for d in died.read() {
        let Ok((tf, h, colors)) = humans.get(d.entity) else { continue };
        bursts.write(body_burst(tf, h, colors));
        commands.entity(d.entity).despawn();
    }
}

/// Points filling a standing human's shape, colored by height: boots,
/// pants, shirt, then skin (the head).
fn body_burst(tf: &Transform, h: &Hittable, c: &BodyColors) -> Burst {
    let step = 0.07;
    let mut points = Vec::new();
    let (w, steps_y) = ((h.radius / step).ceil() as i32, (h.height / step).ceil() as i32);
    for y in 0..=steps_y {
        let t = y as f32 / steps_y as f32;
        // Narrow at the head and legs, widest at the shoulders.
        let r = h.radius * if t > 0.84 { 0.45 } else if t < 0.48 { 0.6 } else { 1.0 };
        let color = if t < 0.06 {
            c.boots
        } else if t < 0.48 {
            c.pants
        } else if t < 0.84 {
            c.shirt
        } else {
            c.skin
        };
        for z in -w..=w {
            for x in -w..=w {
                let o = Vec2::new(x as f32, z as f32) * step;
                if o.length() <= r {
                    points.push((tf.translation + tf.rotation * Vec3::new(o.x, t * h.height, o.y * 0.6), color));
                }
            }
        }
    }
    Burst { points, size: step, fling: Vec3::ZERO }
}

pub(crate) fn flee(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flee, &mut Creature, &Transform)>) {
    for (e, mut f, mut c, tf) in &mut q {
        f.left -= time.delta_secs();
        if f.left <= 0.0 {
            c.chase = None;
            c.speed = WALK;
            commands.entity(e).remove::<Flee>();
            continue;
        }
        let away = (tf.translation - f.from).with_y(0.0).normalize_or(Vec3::X);
        c.chase = Some(tf.translation + away * 6.0);
        c.speed = RUN;
    }
}

// ── Rig proportions ────────────────────────────────────────────────────────

/// Joint layout (model units, before the root's scale).
#[derive(Clone, Copy, Debug)]
struct Rig {
    hip_height: f32,
    /// Pelvis → torso joint.
    torso_at: f32,
    /// Torso → head joint.
    head_at: f32,
    /// Torso → shoulder (x is per side).
    shoulder: Vec2,
    upper_arm: f32,
    hip_x: f32,
    thigh: f32,
    /// Knee to sole.
    shin: f32,
    /// Shoulders' resting outward tilt (rad).
    arm_out: f32,
    /// Meters per stride (two steps).
    stride: f32,
    /// Base scale (multiplied by `HumanLook::height`).
    scale: f32,
    /// Standing height before scaling (for the hit capsule).
    height: f32,
}

/// The eye, in the human's model space: where an armed human wields from
/// (its "camera"). Head joint (hip + torso + head offsets) plus eye height.
pub const EYE: Vec3 = Vec3::new(0.0, 0.98 + 0.06 + 0.57 + 0.12, -0.06);

const RIG: Rig = Rig {
    hip_height: 0.98,
    torso_at: 0.06,
    head_at: 0.57,
    shoulder: Vec2::new(0.255, 0.46),
    upper_arm: 0.3,
    hip_x: 0.088,
    thigh: 0.48,
    shin: 0.495,
    arm_out: 0.16,
    stride: 1.7,
    scale: 1.0,
    height: 1.88,
};

/// A goblin's legs, of a human's.
const GOBLIN_LEGS: f32 = 0.68;

/// Goblin: legs two thirds as long (and the hips that much lower), wider
/// hips and shoulders round a barrel chest, arms swinging out more, short
/// steps.
const GOBLIN_RIG: Rig = Rig {
    hip_height: 0.98 * GOBLIN_LEGS,
    torso_at: 0.06,
    head_at: 0.57,
    shoulder: Vec2::new(0.3, 0.44),
    upper_arm: 0.3,
    hip_x: 0.105,
    thigh: 0.48 * GOBLIN_LEGS,
    shin: 0.495 * GOBLIN_LEGS,
    arm_out: 0.3,
    stride: 1.7 * GOBLIN_LEGS,
    scale: 1.0,
    height: 0.98 * GOBLIN_LEGS + 0.06 + 0.57 + 0.33,
};

/// Meshes for each body part, in joint-local space.
struct Parts {
    hips: MeshBuilder,
    torso: MeshBuilder,
    head: MeshBuilder,
    upper_arm: MeshBuilder,
    forearm: MeshBuilder,
    thigh: MeshBuilder,
    shin: MeshBuilder,
    /// A tail (on its own joint behind the pelvis), if any.
    tail: MeshBuilder,
    /// Spawn drifting fog motes around the head (rice hat).
    shroud: bool,
}

const INK: Color = Color::srgb(0.07, 0.06, 0.07);
const WHITE: Color = Color::srgb(0.97, 0.97, 0.95);

/// Body part meshes. `side` is the limbs' side (-1 left, +1 right) so
/// asymmetric muscles can sit on the inside or outside.
fn parts(l: HumanLook, side: f32) -> Parts {
    let mut p = Parts {
        hips: MeshBuilder::new(),
        torso: MeshBuilder::new(),
        head: MeshBuilder::new(),
        upper_arm: MeshBuilder::new(),
        forearm: MeshBuilder::new(),
        thigh: MeshBuilder::new(),
        shin: MeshBuilder::new(),
        tail: MeshBuilder::new(),
        shroud: false,
    };
    // Torso and limbs are muscled tubes (`MeshBuilder::limb`): one
    // continuous surface per part, swollen by each muscle group, so
    // muscles blend instead of sitting on top as lumps. `side` puts
    // inner muscles (the teardrop above the knee, the inner calf) on
    // the inside.
    let belt = Color::srgb(0.22, 0.14, 0.09);
    let out = Vec3::X * side;
    let (front_dir, back) = (Vec3::NEG_Z, Vec3::Z);
    // Pelvis: a tube flaring from the waist over the hips, with
    // glutes, narrowing into the crotch. The belt wraps it.
    p.hips.limb(
        Vec3::Y * -0.13,
        Vec3::Y * 0.09,
        14,
        20,
        0.68,
        // Rounded underneath (not a straight cone into the crotch).
        &[(0.0, 0.077), (0.07, 0.121), (0.15, 0.149), (0.28, 0.167), (0.45, 0.176), (0.65, 0.171), (1.0, 0.15)],
        &[
            // Glutes: two round masses with a soft groove between,
            // low enough to flow over the back of the thighs.
            Bulge::new((0.0, 0.27, 0.66), Vec3::new(0.5, 0.0, 1.0), 0.62, 0.037),
            Bulge::new((0.0, 0.27, 0.66), Vec3::new(-0.5, 0.0, 1.0), 0.62, 0.037),
            // Upper mass, so each glute is round rather than a teardrop.
            // Ends just under the belt.
            Bulge::new((0.22, 0.5, 0.75), Vec3::new(0.5, 0.0, 1.0), 0.62, 0.025),
            Bulge::new((0.22, 0.5, 0.75), Vec3::new(-0.5, 0.0, 1.0), 0.62, 0.025),
        ],
        |_| l.pants,
    );
    let band = Tube { a: Vec3::Y * 0.035, b: Vec3::Y * 0.095, squash: 0.7, radius: &[(0.0, 0.176), (1.0, 0.161)], bulges: &[] };
    p.hips.limb(band.a, band.b, 1, 14, band.squash, band.radius, band.bulges, |_| belt);
    // The buckle sits on the band's curved front, facing out.
    let buckle = band.point(0.5, Vec3::NEG_Z) + Vec3::NEG_Z * 0.004;
    p.hips.cuboid(buckle, Vec3::new(0.03, 0.024, 0.005), Color::srgb(0.85, 0.68, 0.25));
    p.hips.cuboid(buckle + Vec3::NEG_Z * 0.003, Vec3::new(0.018, 0.012, 0.004), belt);

    // Torso: waist → ribcage → chest → shoulder line, then pecs,
    // lats, traps, shoulder blades and a hint of abs.
    let torso_muscles = [
        // Pecs: two broad plates meeting at the sternum.
        Bulge::new((0.55, 0.76, 0.9), Vec3::new(0.55, 0.0, -1.0), 0.75, 0.051),
        Bulge::new((0.55, 0.76, 0.9), Vec3::new(-0.55, 0.0, -1.0), 0.75, 0.051),
        // Lats: flaring the back out toward the armpits.
        Bulge::new((0.25, 0.68, 0.86), Vec3::new(1.0, 0.0, 0.45), 0.7, 0.06),
        Bulge::new((0.25, 0.68, 0.86), Vec3::new(-1.0, 0.0, 0.45), 0.7, 0.06),
        // Shoulder line: carries the torso out to meet the arms.
        Bulge::new((0.68, 0.88, 1.0), Vec3::X, 0.75, 0.05),
        Bulge::new((0.68, 0.88, 1.0), Vec3::NEG_X, 0.75, 0.05),
        // Traps: sloping up from the shoulders to the neck.
        Bulge::new((0.82, 0.97, 1.0), Vec3::new(0.7, 0.0, 0.5), 0.8, 0.06),
        Bulge::new((0.82, 0.97, 1.0), Vec3::new(-0.7, 0.0, 0.5), 0.8, 0.06),
        // Shoulder blades.
        Bulge::new((0.5, 0.75, 0.92), Vec3::new(0.5, 0.0, 1.0), 0.5, 0.025),
        Bulge::new((0.5, 0.75, 0.92), Vec3::new(-0.5, 0.0, 1.0), 0.5, 0.025),
        // Abs and obliques.
        Bulge::new((0.05, 0.3, 0.52), front_dir, 0.6, 0.02),
        Bulge::new((0.0, 0.25, 0.5), Vec3::new(1.0, 0.0, -0.3), 0.5, 0.017),
        Bulge::new((0.0, 0.25, 0.5), Vec3::new(-1.0, 0.0, -0.3), 0.5, 0.017),
    ];
    p.torso.limb_painted(
        Vec3::ZERO,
        Vec3::Y * 0.54,
        9,
        12,
        0.62,
        &[(0.0, 0.149), (0.3, 0.159), (0.65, 0.2), (0.85, 0.215), (1.0, 0.13)],
        &torso_muscles,
        |t, out| lizard_belly(l, t, out, 6.0).unwrap_or(l.shirt),
    );
    p.torso.prism(Vec3::Y * 0.5, Vec3::Y * 0.61, 0.078, 0.068, 7, 1.0, l.skin);

    let steel = Color::srgb(0.6, 0.62, 0.66);
    let brass = Color::srgb(0.78, 0.6, 0.26);
    match l.headgear {
        Headgear::Face => {
        // Head: one sculpted tube from chin to crown: jaw, chin,
        // cheekbones, brow ridge, nose and the back of the skull are
        // bulges. Features are placed on its surface (`Tube::point`).
        let side_dir = |x: f32, z: f32| Vec3::new(x, 0.0, z).normalize();
        let head_shape = [
            Bulge::new((0.38, 0.5, 0.62), side_dir(0.75, -1.0), 0.45, 0.01),         // cheekbones
            Bulge::new((0.38, 0.5, 0.62), side_dir(-0.75, -1.0), 0.45, 0.01),
            Bulge::new((0.56, 0.63, 0.72), front_dir, 0.95, 0.011),                  // brow ridge
            Bulge::new((0.45, 0.72, 0.97), back, 1.0, 0.02),                         // back of the skull
        ];
        let skull = Tube {
            a: Vec3::new(0.0, -0.01, -0.012),
            b: Vec3::new(0.0, 0.24, 0.012),
            squash: 1.12,
            radius: &[(0.0, 0.03), (0.1, 0.052), (0.3, 0.072), (0.55, 0.084), (0.8, 0.082), (0.94, 0.058), (1.0, 0.02)],
            bulges: &head_shape,
        };
        p.head.limb(skull.a, skull.b, 12, 14, skull.squash, skull.radius, skull.bulges, |_| l.skin);
        // Jaw: a flat-planed solid traced from the jaw outline (chin →
        // jawline rising to the angle under the ear → back), so the chin
        // and jawline have crisp edges.
        let jaw_bottom = [(0.02, -0.002, -0.096), (0.05, 0.016, -0.067), (0.067, 0.047, -0.006), (0.04, 0.062, 0.03)];
        let jaw_top = [(0.022, 0.047, -0.079), (0.05, 0.072, -0.055), (0.066, 0.102, -0.008), (0.042, 0.112, 0.03)];
        let around = |pts: &[(f32, f32, f32); 4]| -> Vec<Vec3> {
            let right = pts.iter().map(|&(x, y, z)| Vec3::new(x, y, z));
            let left = pts.iter().rev().map(|&(x, y, z)| Vec3::new(-x, y, z));
            right.chain(left).collect()
        };
        p.head.band(&around(&jaw_bottom), &around(&jaw_top), l.skin);
        // Nose: a faceted wedge from the bridge down to the tip, with
        // wings at its base.
        let face_at = |t: f32| skull.point(t, Vec3::NEG_Z);
        let (base, bridge) = (face_at(0.355), face_at(0.6));
        p.head.band(
            &[base + Vec3::new(0.019, 0.0, 0.006), base + Vec3::new(0.0, -0.004, -0.036), base + Vec3::new(-0.019, 0.0, 0.006)],
            &[bridge + Vec3::new(0.008, 0.0, 0.004), bridge + Vec3::new(0.0, 0.0, -0.007), bridge + Vec3::new(-0.008, 0.0, 0.004)],
            l.skin,
        );
        let lips = l.skin.mix(&Color::srgb(0.7, 0.32, 0.3), 0.55);
        for x in [-1.0f32, 1.0] {
            // Almond eye: white, colored iris, pupil, glint.
            let eye = skull.point(0.55, side_dir(0.42 * x, -1.0)) + Vec3::Z * 0.004;
            p.head.blob(eye, Vec3::new(0.0195, 0.0115, 0.009), 0.0, 1, WHITE, |_| true);
            p.head.blob(eye + Vec3::new(-0.002 * x, 0.0, -0.005), Vec3::new(0.0102, 0.0102, 0.0068), 0.0, 2, l.eyes, |_| true);
            p.head.blob(eye + Vec3::new(-0.002 * x, 0.0, -0.0095), Vec3::splat(0.005), 0.0, 3, INK, |_| true);
            p.head.blob(eye + Vec3::new(0.002 - 0.004 * x, 0.0045, -0.0125), Vec3::splat(0.002), 0.0, 4, WHITE, |_| true);
            // Upper lid line.
            let lid = eye + Vec3::new(0.0, 0.0102, -0.0045);
            p.head.prism(lid + Vec3::X * (-0.0195 * x), lid + Vec3::new(0.0195 * x, -0.0025, 0.0), 0.0026, 0.0019, 4, 1.0, INK);
            // Eyebrow: thick at the inner end, tapering up and out.
            let inner = skull.point(0.645, side_dir(0.16 * x, -1.0)) + Vec3::NEG_Z * 0.003;
            let outer = skull.point(0.665, side_dir(0.62 * x, -1.0)) + Vec3::NEG_Z * 0.002;
            p.head.prism(inner, outer, 0.0065, 0.0035, 4, 0.7, l.hair);
            // Ears.
            let ear = skull.point(0.5, side_dir(x, 0.15));
            p.head.blob(ear + Vec3::new(0.004 * x, 0.0, 0.006), Vec3::new(0.012, 0.028, 0.019), 0.05, 5, l.skin, |_| true);
        }
        // Lips: a slight smile.
        let mouth = |x: f32| skull.point(0.27, side_dir(x, -1.0)) + Vec3::new(0.0, 0.003 * (x * 3.0).powi(2), 0.0);
        p.head.prism(mouth(-0.34), mouth(0.0), 0.003, 0.0058, 5, 0.55, lips);
        p.head.prism(mouth(0.0), mouth(0.34), 0.0058, 0.003, 5, 0.55, lips);
        let lower = |x: f32| mouth(x) + Vec3::new(0.0, -0.007, 0.001);
        p.head.prism(lower(-0.2), lower(0.0), 0.003, 0.006, 5, 0.6, lips);
        p.head.prism(lower(0.0), lower(0.2), 0.006, 0.003, 5, 0.6, lips);
        // Hair: a close cap over the top and back.
        let cap_c = Vec3::new(0.0, 0.148, 0.014);
        // One smooth hairline: high on the forehead, just above the
        // ears, low at the nape.
        p.head.blob(cap_c, Vec3::new(0.102, 0.124, 0.13), 0.04, 21, l.hair, |u| u.y > -0.1 - 0.5 * u.z);

        }
        Headgear::KnightHelm => {
            // Great helm: a faceted steel shell over the whole head,
            // flaring a little at the neck, flat-topped.
            let helm = Tube {
                a: Vec3::new(0.0, -0.045, 0.0),
                b: Vec3::new(0.0, 0.275, 0.006),
                squash: 1.1,
                radius: &[(0.0, 0.118), (0.12, 0.108), (0.6, 0.106), (0.86, 0.1), (0.95, 0.08), (1.0, 0.035)],
                bulges: &[],
            };
            p.head.limb(helm.a, helm.b, 8, 10, helm.squash, helm.radius, helm.bulges, |t| if t < 0.06 || (0.86..0.9).contains(&t) { brass } else { steel });
            let on = |t: f32, ang: f32, out: f32| {
                let d = Vec3::new(ang.sin(), 0.0, -ang.cos());
                helm.point(t, d) + d * out
            };
            // Eye slit across the front.
            for k in 0..6 {
                let (a0, a1) = (-0.85 + k as f32 * 0.34, -0.85 + (k + 1) as f32 * 0.34);
                p.head.prism(on(0.6, a0, 0.0), on(0.6, a1, 0.0), 0.011, 0.011, 4, 0.45, INK);
            }
            // Reinforcing ridge down the face, above and below the slit.
            p.head.prism(on(0.66, 0.0, 0.002), on(0.93, 0.0, 0.0), 0.012, 0.009, 4, 0.6, steel);
            p.head.prism(on(0.08, 0.0, 0.004), on(0.54, 0.0, 0.003), 0.013, 0.012, 4, 0.6, steel);
            // Breathing holes on the right cheek.
            for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)] {
                let at = on(0.26 + 0.075 * j as f32, 0.3 + 0.15 * i as f32, 0.0);
                p.head.blob(at, Vec3::splat(0.0065), 0.0, 40 + i * 2 + j, INK, |_| true);
            }
        }
        Headgear::Goblin => {
            // Big for its body (k): a bald, knobbly skull over a jutting
            // jaw, a long hooked nose under a heavy brow, yellow eyes, fangs
            // up from the lower lip, and long ears swept out and back.
            let k = 1.75;
            let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * k;
            let shade = l.skin.mix(&INK, 0.25);
            let eye = Color::srgb(0.95, 0.85, 0.2);
            p.head.blob(v(0.0, 0.12, 0.008), v(0.082, 0.095, 0.092), 0.1, 50, l.skin, |_| true);
            p.head.blob(v(0.0, 0.05, -0.028), v(0.066, 0.05, 0.068), 0.08, 51, l.skin, |_| true);
            p.head.prism(v(-0.058, 0.148, -0.074), v(0.058, 0.148, -0.074), 0.016 * k, 0.016 * k, 4, 0.6, shade);
            p.head.prism(v(0.0, 0.13, -0.084), v(0.0, 0.07, -0.155), 0.024 * k, 0.006 * k, 5, 0.8, shade);
            p.head.prism(v(-0.032, 0.052, -0.088), v(0.032, 0.052, -0.088), 0.006 * k, 0.006 * k, 4, 0.5, INK);
            for x in [-1.0f32, 1.0] {
                p.head.blob(v(0.031 * x, 0.122, -0.08), v(0.016, 0.012, 0.01), 0.0, 52, eye, |_| true);
                p.head.blob(v(0.031 * x, 0.122, -0.088), Vec3::splat(0.006 * k), 0.0, 53, INK, |_| true);
                p.head.prism(v(0.022 * x, 0.046, -0.089), v(0.02 * x, 0.072, -0.093), 0.007 * k, 0.0005, 4, 1.0, WHITE);
                p.head.prism(v(0.078 * x, 0.13, 0.0), v(0.21 * x, 0.175, 0.05), 0.04 * k, 0.004, 5, 0.35, l.skin);
            }
        }
        Headgear::Lizard => {
            lizard_head(&mut p.head, l);
            // (Big on the broad frame.)
            p.head.stretch(Vec3::splat(1.45));
        }
        Headgear::RiceHat => {
            // A black head under a wide woven cone; fog motes (spawned
            // separately) drift around it.
            p.head.blob(Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.072, 0.098, 0.082), 0.06, 30, Color::srgb(0.015, 0.015, 0.02), |_| true);
            let straw = Color::srgb(0.78, 0.66, 0.42);
            let weave = Color::srgb(0.66, 0.54, 0.32);
            // Stacked cone rings in alternating shades read as weaving.
            let (rim, apex, brim) = (0.185, 0.345, 0.33);
            let rings = 5;
            for k in 0..rings {
                let (t0, t1) = (k as f32 / rings as f32, (k + 1) as f32 / rings as f32);
                let (y0, y1) = (rim + (apex - rim) * t0, rim + (apex - rim) * t1);
                p.head.prism(Vec3::Y * y0, Vec3::Y * y1, brim * (1.0 - t0), brim * (1.0 - t1) + 0.002, 14, 1.0, if k % 2 == 0 { straw } else { weave });
            }
            p.head.prism(Vec3::Y * (rim - 0.008), Vec3::Y * rim, brim + 0.004, brim, 14, 1.0, weave);
            // Knob at the peak.
            p.head.blob(Vec3::Y * (apex + 0.004), Vec3::splat(0.014), 0.05, 33, weave, |_| true);
            p.shroud = true;
        }
    }

    // Upper arm: deltoid capping the shoulder (under the sleeve),
    // biceps in front, triceps behind.
    p.upper_arm.limb(
        Vec3::Y * 0.03,
        Vec3::Y * -0.3,
        8,
        10,
        1.0,
        &[(0.0, 0.055), (0.2, 0.052), (0.6, 0.046), (1.0, 0.04)],
        &[
            Bulge::new((0.0, 0.15, 0.45), out, 1.7, 0.048),
            Bulge::new((0.3, 0.6, 0.92), front_dir, 0.85, 0.037),
            Bulge::new((0.12, 0.45, 0.88), back + out * 0.3, 0.95, 0.034),
        ],
        |t| if t < 0.34 { l.shirt } else { l.skin },
    );
    p.upper_arm.blob(Vec3::ZERO, Vec3::splat(0.058), 0.03, 6, l.shirt, |_| true);
    p.upper_arm.blob(Vec3::new(-0.035 * side, 0.01, 0.0), Vec3::new(0.055, 0.05, 0.065), 0.03, 7, l.shirt, |_| true);
    // Forearm: thick near the elbow, narrow at the wrist; wristband; fist.
    p.forearm.blob(Vec3::ZERO, Vec3::splat(0.043), 0.03, 14, l.skin, |_| true);
    p.forearm.limb(
        Vec3::ZERO,
        Vec3::Y * -0.25,
        7,
        10,
        0.9,
        &[(0.0, 0.042), (0.3, 0.044), (0.7, 0.032), (1.0, 0.03)],
        &[
            Bulge::new((0.0, 0.25, 0.65), out + front_dir * 0.5, 0.9, 0.025),
            Bulge::new((0.0, 0.25, 0.6), -out, 0.8, 0.02),
        ],
        |t| if (0.66..0.92).contains(&t) { belt } else { l.skin },
    );
    p.forearm.blob(Vec3::Y * -0.29, Vec3::new(0.052, 0.062, 0.048), 0.06, 3, l.skin, |_| true);

    // Thigh: quads (outer sweep, the teardrop on the inside above the
    // knee), hamstrings behind, kneecap. The knee stays thick.
    p.thigh.limb(
        // Domed top hidden inside the pelvis; the pelvis carries the
        // hip and glute mass and the thigh grows out from under it.
        Vec3::Y * 0.02,
        Vec3::Y * -0.48,
        14,
        12,
        1.0,
        &[(0.0, 0.025), (0.05, 0.062), (0.12, 0.082), (0.22, 0.088), (0.6, 0.07), (0.86, 0.06), (1.0, 0.06)],
        &[
            // A little fullness at the back top, under the glute.
            Bulge::new((0.08, 0.22, 0.45), back + out * 0.25, 0.9, 0.02),
            Bulge::new((0.05, 0.45, 0.85), front_dir, 1.1, 0.044),
            Bulge::new((0.15, 0.5, 0.78), out + front_dir * 0.2, 0.7, 0.031),
            Bulge::new((0.55, 0.78, 0.94), -out + front_dir * 0.7, 0.6, 0.037),
            Bulge::new((0.05, 0.42, 0.85), back, 1.0, 0.037),
            Bulge::new((0.88, 0.96, 1.0), front_dir, 0.55, 0.024),
        ],
        |_| l.pants,
    );
    // Shin: calf bulging behind (inner head lower), shin muscle in
    // front, then the boot.
    p.shin.blob(Vec3::ZERO, Vec3::splat(0.06), 0.03, 19, l.pants, |_| true);
    p.shin.limb(
        Vec3::ZERO,
        Vec3::Y * -0.3,
        8,
        10,
        1.0,
        &[(0.0, 0.058), (0.15, 0.052), (0.5, 0.045), (1.0, 0.038)],
        &[
            Bulge::new((0.05, 0.35, 0.75), back + out * 0.3, 1.0, 0.044),
            Bulge::new((0.08, 0.42, 0.8), back - out * 0.6, 0.6, 0.024),
            Bulge::new((0.1, 0.35, 0.75), front_dir + out * 0.4, 0.5, 0.017),
        ],
        |_| l.pants,
    );
    p.shin.prism(Vec3::Y * -0.27, Vec3::Y * -0.42, 0.064, 0.06, 7, 1.0, l.boots);
    p.shin.cuboid(Vec3::new(0.0, -0.45, -0.05), Vec3::new(0.065, 0.045, 0.125), l.boots);
    if l.build == Build::Goblin {
        goblin_body(&mut p, l, side);
    }
    if l.build == Build::Lizard {
        lizard_body(&mut p, l, side);
    }
    p
}

/// Bone and claw.
const IVORY: Color = Color::srgb(0.9, 0.86, 0.72);

/// A fin-like spine from `at`, pointing along `dir` (`len` long).
fn spine(b: &mut MeshBuilder, at: Vec3, dir: Vec3, len: f32, color: Color) {
    b.prism(at, at + dir.normalize() * len, len * 0.35, 0.002, 4, 0.4, color);
}

/// A lizard's head (head joint space: +y up, -z forward; stretched 1.45×
/// afterwards): a round skull with heavy jaw muscles behind a long, boxy,
/// flat-topped snout, a pale lower jaw and throat, the upper lip's teeth
/// overhanging the lower, amber slit-pupilled eyes under a heavy brow, two
/// thick ivory horns curving back, and a short crest down the back of the
/// skull.
fn lizard_head(h: &mut MeshBuilder, l: HumanLook) {
    let (scales, dark, pale) = (l.skin, l.boots, l.hair.mix(&l.skin, 0.2));
    h.blob(Vec3::new(0.0, 0.115, 0.025), Vec3::new(0.072, 0.072, 0.08), 0.06, 60, scales, |_| true);
    // Jaw muscles, broadening the back of the head.
    h.blob(Vec3::new(0.0, 0.08, 0.005), Vec3::new(0.074, 0.048, 0.068), 0.05, 63, scales, |_| true);
    // Snout: crisp planes from a broad base to a blunt tip, its top flat,
    // its underside the mouth line.
    let section = |z: f32, w: f32, y0: f32, h: f32| -> Vec<Vec3> {
        [(-1.0, 0.0), (-0.92, 0.7), (-0.55, 1.0), (0.55, 1.0), (0.92, 0.7), (1.0, 0.0)].iter().map(|&(x, y)| Vec3::new(x * w, y0 + y * h, z)).collect()
    };
    h.band(&section(-0.01, 0.062, 0.068, 0.062), &section(-0.218, 0.041, 0.066, 0.036), scales);
    // Lower jaw (pale), a little narrower, and the throat behind it.
    let jaw = |z: f32, w: f32, y1: f32, h: f32| -> Vec<Vec3> {
        [(-1.0, 0.0), (-0.75, -1.0), (0.75, -1.0), (1.0, 0.0)].iter().map(|&(x, y)| Vec3::new(x * w, y1 + y * h, z)).collect()
    };
    h.band(&jaw(0.03, 0.06, 0.068, 0.042), &jaw(-0.205, 0.035, 0.064, 0.018), pale);
    h.blob(Vec3::new(0.0, 0.05, 0.02), Vec3::new(0.056, 0.034, 0.06), 0.05, 64, pale, |_| true);
    for x in [-1.0f32, 1.0] {
        // The mouth line, and the upper teeth hanging over the lower jaw.
        h.prism(Vec3::new(0.039 * x, 0.066, -0.205), Vec3::new(0.06 * x, 0.068, 0.0), 0.004, 0.005, 4, 1.0, INK);
        for k in 0..3 {
            let s = k as f32 / 2.0;
            let at = Vec3::new((0.041 + 0.012 * s) * x, 0.068, -0.19 + 0.07 * s);
            h.prism(at, at + Vec3::new(0.002 * x, -0.02, 0.0), 0.006, 0.0005, 4, 1.0, IVORY);
        }
        // Eye: an amber bulb with a slit pupil, under a heavy brow.
        let eye = Vec3::new(0.058 * x, 0.13, -0.035);
        h.blob(eye, Vec3::new(0.017, 0.02, 0.021), 0.0, 61, l.eyes, |_| true);
        h.cuboid(eye + Vec3::new(0.0155 * x, 0.0, -0.002), Vec3::new(0.002, 0.014, 0.0035), INK);
        h.prism(Vec3::new(0.03 * x, 0.157, -0.085), Vec3::new(0.07 * x, 0.152, -0.005), 0.018, 0.013, 5, 0.7, dark);
        // Nostril, on top near the tip.
        h.blob(Vec3::new(0.016 * x, 0.1, -0.205), Vec3::splat(0.007), 0.0, 62, INK, |_| true);
        // Horns: thick at the root, curving back and a little out.
        let horn = [Vec3::new(0.045 * x, 0.158, 0.03), Vec3::new(0.068 * x, 0.192, 0.09), Vec3::new(0.082 * x, 0.207, 0.16), Vec3::new(0.088 * x, 0.2, 0.225)];
        h.sweep(&horn, 6, 5, 0.85, &[(0.0, 0.023), (0.6, 0.013), (1.0, 0.002)], |_, _| IVORY);
    }
    // Crest: a few spines down the back of the skull.
    for i in 0..3 {
        let at = Vec3::new(0.0, 0.18 - 0.04 * i as f32, 0.03 + 0.04 * i as f32);
        spine(h, at, Vec3::new(0.0, 0.5, 1.0), 0.06 - 0.01 * i as f32, dark);
    }
}

/// A lizard's pale belly and throat: the faces of the front (`out`)
/// of the torso or neck, in broad bands like scutes (`bands` over its
/// length); `None` elsewhere.
fn lizard_belly(l: HumanLook, t: f32, out: Vec3, bands: f32) -> Option<Color> {
    (l.build == Build::Lizard && out.z < -0.8).then(|| if ((t * bands) as u32).is_multiple_of(2) { l.hair } else { l.hair.mix(&l.skin, 0.3) })
}

/// Lizardfolk on the human parts (whose shirt, pants and skin are all the
/// scales; the torso's front is already the pale belly): a heavier build,
/// a thick neck with a pale throat, spines down the back, a loincloth off
/// the belt, clawed hands, three-toed clawed feet in place of boots, and a
/// long, thick tail curving down to the ground.
fn lizard_body(p: &mut Parts, l: HumanLook, side: f32) {
    let (scales, dark) = (l.skin, l.boots);
    let front = Vec3::NEG_Z;
    let out = Vec3::X * side;
    // The torso's back (its tube, without the muscles).
    let torso = Tube { a: Vec3::ZERO, b: Vec3::Y * 0.54, squash: 0.62, radius: &[(0.0, 0.149), (0.3, 0.159), (0.65, 0.2), (0.85, 0.215), (1.0, 0.13)], bulges: &[] };
    // A thick neck, pale down the throat.
    p.torso.limb_painted(Vec3::Y * 0.46, Vec3::Y * 0.63, 2, 8, 0.95, &[(0.0, 0.095), (1.0, 0.08)], &[], |t, dir| lizard_belly(l, t, dir, 2.0).unwrap_or(scales));
    // Spines down the back.
    for k in 0..6 {
        let t = 0.12 + 0.15 * k as f32;
        let at = torso.point(t, Vec3::Z) + Vec3::new(0.0, 0.0, -0.01);
        spine(&mut p.torso, at, Vec3::new(0.0, 0.5, 1.0), 0.075 + 0.03 * (1.0 - (t - 0.5).abs()), dark);
    }
    // Loincloth flaps off the belt, front and back.
    let cloth = Color::srgb(0.42, 0.28, 0.16);
    p.hips.cuboid(Vec3::new(0.0, -0.05, -0.17), Vec3::new(0.085, 0.1, 0.01), cloth);
    p.hips.cuboid(Vec3::new(0.0, -0.06, 0.17), Vec3::new(0.095, 0.11, 0.01), cloth);

    // Forearm: bare scales down to a clawed hand, three thick fingers
    // half-curled (so it holds a weapon or hangs open) and a thumb.
    p.forearm = MeshBuilder::new();
    p.forearm.blob(Vec3::ZERO, Vec3::splat(0.045), 0.03, 14, scales, |_| true);
    p.forearm.limb(
        Vec3::ZERO,
        Vec3::Y * -0.25,
        7,
        10,
        0.9,
        &[(0.0, 0.044), (0.3, 0.046), (0.7, 0.035), (1.0, 0.032)],
        &[Bulge::new((0.0, 0.25, 0.65), out + front * 0.5, 0.9, 0.027), Bulge::new((0.0, 0.25, 0.6), -out, 0.8, 0.021)],
        |_| scales,
    );
    p.forearm.blob(Vec3::new(0.0, -0.285, -0.004), Vec3::new(0.05, 0.05, 0.042), 0.06, 3, scales, |_| true);
    for k in 0..3 {
        let x = (k as f32 - 1.0) * 0.024;
        let (knuckle, tip) = (Vec3::new(x, -0.305, -0.034), Vec3::new(x * 1.1, -0.345, -0.042));
        p.forearm.prism(knuckle, tip, 0.015, 0.012, 5, 1.0, scales);
        p.forearm.prism(tip, tip + Vec3::new(0.0, -0.02, -0.022), 0.008, 0.001, 4, 1.0, IVORY);
    }
    let (thumb, thumb_tip) = (Vec3::new(-0.034 * side, -0.27, -0.022), Vec3::new(-0.046 * side, -0.31, -0.045));
    p.forearm.prism(thumb, thumb_tip, 0.016, 0.012, 5, 1.0, scales);
    p.forearm.prism(thumb_tip, thumb_tip + Vec3::new(0.0, -0.018, -0.02), 0.008, 0.001, 4, 1.0, IVORY);

    // Shin and foot: the scaled calf, a narrow ankle, a long foot splaying
    // into three thick clawed toes, and a spur behind.
    p.shin = MeshBuilder::new();
    p.shin.blob(Vec3::ZERO, Vec3::splat(0.06), 0.03, 19, scales, |_| true);
    p.shin.limb(
        Vec3::ZERO,
        Vec3::Y * -0.42,
        8,
        10,
        1.0,
        &[(0.0, 0.058), (0.15, 0.054), (0.55, 0.042), (1.0, 0.034)],
        &[Bulge::new((0.05, 0.35, 0.75), Vec3::Z + out * 0.3, 1.0, 0.044), Bulge::new((0.1, 0.35, 0.75), front + out * 0.4, 0.5, 0.017)],
        |_| scales,
    );
    p.shin.prism(Vec3::new(0.0, -0.44, 0.03), Vec3::new(0.0, -0.46, -0.1), 0.05, 0.046, 6, 0.6, dark);
    for k in 0..3 {
        let a = (k as f32 - 1.0) * 0.36;
        let dir = Vec3::new(a.sin(), 0.0, -a.cos());
        let from = Vec3::new(0.0, -0.465, -0.09);
        let tip = from + dir * 0.1 + Vec3::Y * -0.008;
        p.shin.prism(from, tip, 0.026, 0.018, 5, 0.7, dark);
        p.shin.prism(tip, tip + dir * 0.042 + Vec3::Y * -0.014, 0.013, 0.001, 4, 1.0, IVORY);
    }
    p.shin.prism(Vec3::new(0.0, -0.45, 0.035), Vec3::new(0.0, -0.47, 0.08), 0.014, 0.001, 4, 1.0, IVORY);

    // Heavier all over than a human: broad chest, thick limbs.
    p.torso.stretch(Vec3::new(1.12, 1.0, 1.1));
    p.hips.stretch(Vec3::new(1.12, 1.0, 1.1));
    p.upper_arm.stretch(Vec3::new(1.3, 1.0, 1.3));
    p.forearm.stretch(Vec3::new(1.2, 1.0, 1.2));
    p.thigh.stretch(Vec3::new(1.3, 1.0, 1.3));
    p.shin.stretch(Vec3::new(1.22, 1.0, 1.22));

    // The tail: one thick sweep out of the hips, curving back and down to
    // rest its tip on the ground, pale underneath, with a saw-toothed crest.
    let path = [Vec3::new(0.0, 0.04, -0.07), Vec3::new(0.0, -0.02, 0.18), Vec3::new(0.0, -0.17, 0.47), Vec3::new(0.0, -0.4, 0.76), Vec3::new(0.0, -0.64, 0.99), Vec3::new(0.0, -0.84, 1.17)];
    let radius = [(0.0, 0.125), (0.12, 0.105), (0.5, 0.056), (1.0, 0.01)];
    let belly = l.hair.mix(&scales, 0.2);
    p.tail.sweep(&path, 18, 8, 0.85, &radius, |_, dir| if dir.y < -0.5 { belly } else { scales });
    let n = 9;
    for k in 1..n {
        let s = k as f32 / n as f32;
        let (here, next) = (crate::lowpoly::spline_point(&path, s), crate::lowpoly::spline_point(&path, s + 0.02));
        let along = (next - here).normalize();
        let up = (Vec3::Y - along * along.y).normalize();
        let r = 0.11 * (1.0 - s) + 0.012;
        spine(&mut p.tail, here + up * r * 0.75, up + along * 1.4, 0.08 * (1.0 - s) + 0.02, dark);
    }
}

/// A tail: sways from side to side behind the pelvis.
#[derive(Component)]
struct Tail {
    phase: f32,
}

fn sway_tails(time: Res<Time>, mut tails: Query<(&Tail, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (tail, mut tf) in &mut tails {
        let p = tail.phase + t * 1.7;
        tf.rotation = Quat::from_rotation_y(0.22 * p.sin()) * Quat::from_rotation_x(0.05 * (p * 0.7).cos());
    }
}

/// Goblin proportions on the human parts: a barrel chest swelling into a
/// round pot belly (in place of the athlete's torso), broad hips, stubby
/// thick legs (the human legs, squashed short and fattened) and chunkier
/// arms (left long: they hang to the knees).
fn goblin_body(p: &mut Parts, l: HumanLook, side: f32) {
    let front = Vec3::NEG_Z;
    p.torso = MeshBuilder::new();
    p.torso.limb(
        Vec3::ZERO,
        Vec3::Y * 0.52,
        10,
        14,
        0.88,
        &[(0.0, 0.17), (0.25, 0.235), (0.55, 0.265), (0.8, 0.25), (0.92, 0.2), (1.0, 0.12)],
        &[
            // The pot belly, low and forward.
            Bulge::new((0.02, 0.3, 0.62), front, 1.0, 0.075),
            // Round shoulders meeting the arms.
            Bulge::new((0.65, 0.85, 1.0), Vec3::X, 0.8, 0.045),
            Bulge::new((0.65, 0.85, 1.0), Vec3::NEG_X, 0.8, 0.045),
            // A hunch over the back.
            Bulge::new((0.6, 0.85, 1.0), Vec3::new(0.0, 0.3, 1.0), 0.9, 0.05),
        ],
        |t| if t < 0.12 { Color::srgb(0.22, 0.14, 0.09) } else { l.shirt },
    );
    // A short thick neck, sunk between the shoulders.
    p.torso.prism(Vec3::Y * 0.46, Vec3::Y * 0.6, 0.09, 0.08, 7, 1.0, l.skin);
    p.hips.stretch(Vec3::new(1.2, 1.0, 1.15));
    p.thigh.stretch(Vec3::new(1.25, GOBLIN_LEGS, 1.25));
    p.shin.stretch(Vec3::new(1.2, GOBLIN_LEGS, 1.2));
    p.upper_arm.stretch(Vec3::new(1.45, 1.0, 1.45));
    p.forearm.stretch(Vec3::new(1.55, 1.0, 1.55));
    let _ = side;
}

/// Spawn a human standing at `at` (it settles onto the terrain once that's
/// loaded), wandering within `wander_radius`.
pub fn spawn_human(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &HumanAssets,
    at: Vec3,
    look: HumanLook,
    wander_radius: f32,
    seed: u32,
) -> Entity {
    spawn_human_in(commands, meshes, assets, assets.material.clone(), at, look, wander_radius, seed)
}

/// `spawn_human`, its body made of `material` (vertex colors times it: the
/// Core's own are tinted pale).
#[allow(clippy::too_many_arguments)]
pub fn spawn_human_in(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &HumanAssets,
    material: Handle<StandardMaterial>,
    at: Vec3,
    look: HumanLook,
    wander_radius: f32,
    seed: u32,
) -> Entity {
    let look = look.vivid();
    let r = look.build.rig();
    let material = &material;
    let mut mesh = |b: MeshBuilder| (Mesh3d(meshes.add(b.build())), MeshMaterial3d(material.clone()));
    let left = parts(look, -1.0);
    let shroud = left.shroud;
    let right = parts(look, 1.0);
    let tail_mesh = (!left.tail.is_empty()).then(|| mesh(left.tail));
    let (hips_mesh, torso_mesh, head_mesh) = (mesh(left.hips), mesh(left.torso), mesh(left.head));
    let limbs = [
        (mesh(left.upper_arm), mesh(left.forearm), mesh(left.thigh), mesh(left.shin)),
        (mesh(right.upper_arm), mesh(right.forearm), mesh(right.thigh), mesh(right.shin)),
    ];
    let joint = |commands: &mut Commands, parent: Entity, at: Vec3, mesh: (Mesh3d, MeshMaterial3d<StandardMaterial>)| {
        let e = commands.spawn((Transform::from_translation(at), Visibility::default(), mesh)).id();
        commands.entity(parent).add_child(e);
        e
    };

    let scale = look.height * r.scale;
    let root = commands
        .spawn((
            Name::new("human"),
            Transform::from_translation(at).with_scale(Vec3::splat(scale)),
            Visibility::Hidden,
            Creature::new(at, wander_radius, WALK, seed),
            Hittable { radius: 0.28, height: r.height * scale },
            Stats::default(),
            Health::full(Stats::default().max_health()),
            BodyColors { boots: look.boots, pants: look.pants, shirt: look.shirt, skin: look.skin },
            crate::flash::Flashes,
        ))
        .id();
    let pelvis = joint(commands, root, Vec3::Y * r.hip_height, hips_mesh);
    let torso = joint(commands, pelvis, Vec3::Y * r.torso_at, torso_mesh);
    let head = joint(commands, torso, Vec3::Y * r.head_at, head_mesh);
    if let Some(tail_mesh) = tail_mesh {
        let tail = joint(commands, pelvis, Vec3::new(0.0, -0.04, 0.1), tail_mesh);
        commands.entity(tail).insert(Tail { phase: seed as f32 * 1.3 });
    }
    if shroud {
        // Fog motes swirling around the black head, some trailing below the brim.
        let mut rng = Rng(seed.wrapping_mul(2_246_822_519) | 1);
        for _ in 0..64 {
            let mote = ShroudMote {
                orbit: Vec2::new(rng.range(0.03, 0.15), rng.range(0.03, 0.15)),
                height: rng.range(-0.05, 0.21),
                phase: rng.range(0.0, std::f32::consts::TAU),
                speed: rng.range(0.5, 1.4) * if rng.f() < 0.5 { -1.0 } else { 1.0 },
                size: rng.range(0.022, 0.048),
            };
            let e = commands
                .spawn((mote, Mesh3d(assets.mote.clone()), MeshMaterial3d(assets.fog.clone()), Transform::default(), Visibility::default(), bevy::light::NotShadowCaster))
                .id();
            commands.entity(head).add_child(e);
        }
    }
    let mut shoulders = [root; 2];
    let mut elbows = [root; 2];
    let mut hips = [root; 2];
    let mut knees = [root; 2];
    for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let (upper_arm, forearm, thigh, shin) = &limbs[i];
        shoulders[i] = joint(commands, torso, Vec3::new(r.shoulder.x * side, r.shoulder.y, 0.0), upper_arm.clone());
        elbows[i] = joint(commands, shoulders[i], Vec3::Y * -r.upper_arm, forearm.clone());
        hips[i] = joint(commands, pelvis, Vec3::new(r.hip_x * side, -0.02, 0.0), thigh.clone());
        knees[i] = joint(commands, hips[i], Vec3::Y * -r.thigh, shin.clone());
    }
    commands.entity(root).insert(Human { phase: 0.0, pelvis, torso, head, shoulders, elbows, hips, knees, seed: seed as f32 * 0.618, rig: r, flinch: Default::default(), feet: Default::default() });
    root
}

/// Put a weapon in a human's right hand: it then fights `Foe`s with the
/// same weapon system the player uses (see `armed.rs`).
pub fn arm_human(commands: &mut Commands, human: Entity, assets: &HumanAssets, weapon: WeaponKind, seed: u32) {
    let mesh = match weapon {
        WeaponKind::Spear => assets.spear.clone(),
        _ => assets.sword.clone(),
    };
    // (Fists: nothing in the hand.)
    let shown = if weapon == WeaponKind::Fists { Visibility::Hidden } else { Visibility::default() };
    let visual = commands.spawn((Mesh3d(mesh), MeshMaterial3d(assets.material.clone()), Transform::default(), shown)).id();
    commands.entity(human).add_child(visual).insert(Armed::new(weapon, visual, seed));
}

/// Blows rock the upper body: the torso snaps away from them and twists,
/// the head whips further, and both spring back (on top of the walk and
/// the weapon's pose).
fn flinch(time: Res<Time>, mut humans: Query<(&mut Human, &Transform)>, mut joints: Query<&mut Transform, Without<Human>>) {
    let dt = time.delta_secs().min(0.05);
    for (mut h, root) in &mut humans {
        h.flinch.settle(dt);
        if h.flinch.tilt.length_squared() < 1e-6 && h.flinch.jolt < 1e-3 {
            continue;
        }
        // The whole body rocks a little from the feet, the torso a lot
        // more (squashed by the impact), the head further still.
        if let Ok(mut t) = joints.get_mut(h.pelvis) {
            t.rotation = h.flinch.rotation(root.rotation, 0.25) * t.rotation;
        }
        if let Ok(mut t) = joints.get_mut(h.torso) {
            t.rotation = h.flinch.rotation(root.rotation, 0.9) * t.rotation;
            t.scale = h.flinch.squash();
        }
        if let Ok(mut t) = joints.get_mut(h.head) {
            t.rotation = h.flinch.rotation(root.rotation, 0.6) * t.rotation;
        }
    }
}

/// Upper arm and forearm lengths (model units): shoulder → elbow → fist.
const UPPER_ARM: f32 = 0.3;
const FOREARM: f32 = 0.29;

/// Pose armed humans after the walk cycle: the held weapon goes exactly
/// where `weapon_pose` puts it in the eye frame (as in first person), the
/// torso twists toward the hand, and the right arm reaches it (two-bone IK,
/// elbow down and out).
/// The armed right arm, solved (model space).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArmSolve {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub fist: Vec3,
    pub weapon_rot: Quat,
}

impl ArmSolve {
    /// Inside angle at the elbow (degrees): 180 = straight.
    #[cfg(test)]
    pub fn elbow_degrees(&self) -> f32 {
        let (a, b) = ((self.shoulder - self.elbow).normalize_or_zero(), (self.fist - self.elbow).normalize_or_zero());
        a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
    }
}

/// Torso twist and lean for an armed pose: twist toward the hand (cutting
/// across turns the chest), lean a quarter of the aim pitch.
/// With fists, a punch turns that shoulder into it.
pub(crate) fn torso_turn(combat: &crate::combat::Combat, pitch: f32) -> (f32, f32) {
    let punch = if combat.weapon == WeaponKind::Fists { 0.35 * (combat.fists[1].out.max(0.0) - combat.fists[0].out.max(0.0)) } else { 0.0 };
    ((-combat.hand_offset.x * 0.9 + punch).clamp(-0.6, 0.6), pitch * 0.25)
}

/// Solve the right arm: the weapon goes where `weapon_pose` puts it in the
/// eye frame (as in first person); the arm reaches it with two-bone IK,
/// elbow down and out. `torso_m` is the torso's model-space transform after
/// the twist and lean.
pub(crate) fn solve_arm(combat: &crate::combat::Combat, pitch: f32, scale: f32, eye: Vec3, rig_shoulder: Vec2, torso_m: Transform) -> ArmSolve {
    let (hand_v, rot_v) = weapon_pose(combat);
    solve_arm_to(hand_v, rot_v, 1.0, pitch, scale, eye, rig_shoulder, torso_m)
}

/// Solve one arm (`side` -1 left, 1 right) to put its fist at `hand_v`
/// (view space, meters) holding something turned `rot_v`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn solve_arm_to(hand_v: Vec3, rot_v: Quat, side: f32, pitch: f32, scale: f32, eye: Vec3, rig_shoulder: Vec2, torso_m: Transform) -> ArmSolve {
    let eye_rot = Quat::from_rotation_x(pitch);
    // View space (meters) → model space.
    let target = eye + eye_rot * (hand_v / scale);
    let mut shoulder = torso_m.transform_point(Vec3::new(rig_shoulder.x * side, rig_shoulder.y, 0.0));

    // Reach: the shoulder can come forward a little; past that the arm
    // straightens and the fist stops at full reach.
    let reach = UPPER_ARM + FOREARM - 0.002;
    let to = target - shoulder;
    let excess = to.length() - reach;
    if excess > 0.0 {
        shoulder += to.normalize() * excess.min(0.08);
    }
    let to = target - shoulder;
    let dist = to.length().clamp(0.05, reach);
    let dir = to.normalize_or(Vec3::NEG_Y);
    let fist = shoulder + dir * dist;
    // Elbow: law of cosines, bending toward the pole (down, out, back).
    let along = (UPPER_ARM * UPPER_ARM - FOREARM * FOREARM + dist * dist) / (2.0 * dist);
    let lift = (UPPER_ARM * UPPER_ARM - along * along).max(0.0).sqrt();
    let pole = Vec3::new(0.55 * side, -1.0, 0.45);
    let bend = (pole - dir * pole.dot(dir)).normalize_or(Vec3::NEG_Y);
    let elbow = shoulder + dir * along + bend * lift;
    ArmSolve { shoulder, elbow, fist, weapon_rot: eye_rot * rot_v }
}

/// The torso's model-space transform when standing still (no walk cycle),
/// after the armed twist and lean: for measuring arm poses in tests.
#[cfg(test)]
pub(crate) fn standing_torso(combat: &crate::combat::Combat, pitch: f32) -> Transform {
    let (twist, lean) = torso_turn(combat, pitch);
    let pelvis = Transform::from_translation(Vec3::Y * RIG.hip_height);
    let torso = Transform::from_translation(Vec3::Y * RIG.torso_at).with_rotation(Quat::from_rotation_y(twist) * Quat::from_rotation_x(lean));
    pelvis.mul_transform(torso)
}

#[cfg(test)]
pub(crate) const RIG_SHOULDER: Vec2 = RIG.shoulder;

/// Pose armed humans after the walk cycle: torso twist and lean, head on
/// the aim, right arm reaching the weapon (see `solve_arm`).
fn pose_armed(armed: Query<(&Armed, &Human, &Transform)>, mut joints: Query<&mut Transform, Without<Human>>) {
    for (a, h, root) in &armed {
        // Weapon put away (the player's Tab): arms hang as in the walk.
        if !a.combat.enabled {
            continue;
        }
        let scale = root.scale.y.max(0.1);
        let (twist, lean) = torso_turn(&a.combat, a.pitch);
        if let Ok(mut t) = joints.get_mut(h.torso) {
            t.rotation = Quat::from_rotation_y(twist) * Quat::from_rotation_x(lean) * t.rotation;
        }
        // The head turns back onto the aim and tilts the rest of the way.
        if let Ok(mut t) = joints.get_mut(h.head) {
            t.rotation = Quat::from_rotation_y(-twist) * Quat::from_rotation_x(a.pitch - lean);
        }
        let (Ok(pelvis), Ok(torso)) = (joints.get(h.pelvis).copied(), joints.get(h.torso).copied()) else { continue };
        let torso_m = pelvis.mul_transform(torso);
        // Fists: both arms reach their fists. A weapon: the right arm holds it.
        let arms = if a.combat.weapon == WeaponKind::Fists {
            [0, 1].map(|i| Some(solve_arm_to(fist_pose(&a.combat, i), Quat::IDENTITY, if i == 0 { -1.0 } else { 1.0 }, a.pitch, scale, a.eye, h.rig.shoulder, torso_m)))
        } else {
            [None, Some(solve_arm(&a.combat, a.pitch, scale, a.eye, h.rig.shoulder, torso_m))]
        };
        for (i, solved) in arms.into_iter().enumerate() {
            let Some(arm) = solved else { continue };
            let upper_rot = Quat::from_rotation_arc(Vec3::NEG_Y, (arm.elbow - arm.shoulder).normalize_or(Vec3::NEG_Y));
            let fore_rot = Quat::from_rotation_arc(Vec3::NEG_Y, (arm.fist - arm.elbow).normalize_or(Vec3::NEG_Y));
            if let Ok(mut t) = joints.get_mut(h.shoulders[i]) {
                t.translation = torso_m.rotation.inverse() * (arm.shoulder - torso_m.translation);
                t.rotation = torso_m.rotation.inverse() * upper_rot;
            }
            if let Ok(mut t) = joints.get_mut(h.elbows[i]) {
                t.rotation = upper_rot.inverse() * fore_rot;
            }
        }
        let Some(arm) = arms[1] else { continue };
        // The weapon in the fist (counter the root's scale so it matches
        // the hit tests, which work in meters).
        if let Ok(mut t) = joints.get_mut(a.visual) {
            t.translation = arm.fist;
            t.rotation = arm.weapon_rot;
            t.scale = Vec3::splat(1.0 / scale);
        }
    }
}

/// Standing stance: thighs angled out (rad; ~6 cm wider per foot), hips
/// flexed forward, knees bent (twice the hip flex keeps the knee over the
/// toes).
const STANCE_SPLAY: f32 = 0.12;
const STANCE_HIP_FLEX: f32 = 0.12;
const STANCE_KNEE: f32 = 0.26;
/// Fighting stance (armed humans engaging a foe): about twice as wide and
/// low.
const FIGHT_SPLAY: f32 = 0.24;
const FIGHT_HIP_FLEX: f32 = 0.24;
const FIGHT_KNEE: f32 = 0.5;

/// The player's own body: a human that stands where the player stands,
/// posed from the player's weapon (`Combat`) and movement. In first person
/// its head is hidden and its arm and weapon are the viewmodel; V shows it
/// from behind.
#[derive(Component)]
pub struct PlayerBody {
    pub player: Entity,
    /// Horizontal velocity (m/s, world).
    velocity: Vec3,
    /// How far the hips drop for a crouch (model units).
    crouch: f32,
    /// Is the head on the shadow-only layer (first person) right now?
    head_shadow_only: Option<bool>,
}

/// The player's look: a lizardfolk (the dungeon's avatar).
fn player_look() -> HumanLook {
    HumanLook::lizard_in(Color::srgb(0.24, 0.46, 0.3), 1.0)
}

/// Give each new player a body (armed with the player's current weapon).
fn attach_player_body(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<HumanAssets>,
    combat: Res<crate::combat::Combat>,
    players: Query<(Entity, &Transform), Added<crate::player::FirstPerson>>,
) {
    for (player, tf) in &players {
        let body = spawn_human(&mut commands, &mut meshes, &assets, tf.translation, player_look(), 0.0, 0);
        // Not a creature (it goes where the player goes) and not a target
        // (the player's own strikes would hit it).
        // The player's stats and health live on the player, not the body.
        commands.entity(body).remove::<(Creature, Hittable, Stats, Health)>().insert((PlayerBody { player, velocity: Vec3::ZERO, crouch: 0.0, head_shadow_only: None }, Visibility::Inherited));
        arm_human(&mut commands, body, &assets, combat.weapon, 0);
    }
}

/// How far (m) the player's body slides back under the camera looking
/// straight down.
const PLAYER_LOOK_DOWN_LEAN: f32 = 0.3;

/// Body scale for the player: its standing eye (with the stance's knee bend)
/// at the player's standing eye height.
fn player_body_scale(fp: &crate::player::FirstPerson) -> f32 {
    let (splay, flex, knee) = (STANCE_SPLAY, STANCE_HIP_FLEX, STANCE_KNEE);
    let sink = RIG.thigh * (1.0 - flex.cos() * splay.cos()) + RIG.shin * (1.0 - (knee - flex).cos());
    fp.standing_eye() / (EYE.y - sink)
}

/// Put the player's body where the player is and hand it the player's
/// weapon state, aim and movement.
#[allow(clippy::type_complexity)]
fn sync_player_body(
    mut commands: Commands,
    time: Res<Time>,
    children: Query<&Children>,
    combat: Res<crate::combat::Combat>,
    assets: Res<HumanAssets>,
    players: Query<(&crate::player::FirstPerson, &Transform)>,
    mut bodies: Query<(&mut PlayerBody, &mut Armed, &mut Transform, &Human), Without<crate::player::FirstPerson>>,
    mut parts: Query<(&mut Visibility, Option<&mut Mesh3d>), Without<PlayerBody>>,
) {
    let dt = time.delta_secs();
    for (mut body, mut armed, mut tf, h) in &mut bodies {
        let Ok((fp, feet)) = players.get(body.player) else { continue };
        let scale = player_body_scale(fp);
        // The eye column over the feet (the rig's eye is a little forward).
        // Looking down, the eye leans out over the chest (the body slides
        // back under the camera) so the chest doesn't fill the view.
        let lean = PLAYER_LOOK_DOWN_LEAN * (-fp.pitch.sin()).max(0.0);
        tf.rotation = feet.rotation;
        tf.translation = feet.translation - feet.rotation * Vec3::new(0.0, 0.0, EYE.z * scale - lean);
        tf.scale = Vec3::splat(scale);
        body.velocity = if fp.flying { Vec3::ZERO } else { fp.velocity.with_y(0.0) };
        let view_eye = if fp.view_eye.is_finite() { fp.view_eye } else { fp.eye_height() };
        body.crouch = ((fp.standing_eye() - view_eye) / scale).max(0.0);

        // Same weapon state as the player's; posed from the real eye.
        armed.combat = combat.clone();
        armed.pitch = fp.pitch;
        armed.eye = Vec3::new(0.0, view_eye / scale, EYE.z - lean / scale);
        let fighting = if combat.enabled && combat.engaged() { 1.0 } else { 0.0 };
        armed.fight += (fighting - armed.fight) * (1.0 - (-8.0 * dt).exp());
        if let Ok((mut vis, mesh)) = parts.get_mut(armed.visual) {
            *vis = if combat.enabled && !matches!(combat.weapon, WeaponKind::Bow | WeaponKind::Fists) { Visibility::Inherited } else { Visibility::Hidden };
            if let Some(mut mesh) = mesh {
                let want = match (combat.weapon, combat.grade) {
                    (WeaponKind::Spear, Grade::Wood) => &assets.branch_spear,
                    (WeaponKind::Spear, _) => &assets.spear,
                    (_, Grade::Wood) => &assets.branch_sword,
                    _ => &assets.sword,
                };
                if mesh.0 != *want {
                    mesh.0 = want.clone();
                }
            }
        }
        // First person: no head in front of the camera, but still its
        // shadow (the head and helmet move to the shadow-only layer).
        let shadow_only = !fp.third_person;
        if body.head_shadow_only != Some(shadow_only) {
            body.head_shadow_only = Some(shadow_only);
            let layers = bevy::camera::visibility::RenderLayers::layer(if shadow_only { crate::atmosphere::SHADOW_ONLY_LAYER } else { 0 });
            for e in std::iter::once(h.head).chain(children.iter_descendants(h.head)) {
                commands.entity(e).insert(layers.clone());
            }
        }
    }
}

/// Step the feet for one frame of footwork. `velocity` is the body's (model
/// units/s, body frame: x right, y forward); planted feet hold their spot on
/// the ground, so they slide back under the body by it. `strike` is the
/// armed brain's step under way (foot, where it lands in meters relative to
/// its stance spot, seconds left): that foot steps there. Otherwise a foot
/// that has ended up too far from its stance spot, or with the feet
/// crossing (`half_width`: each foot's stance spot from the middle), is
/// gathered back, one at a time.
fn step_feet(feet: &mut [Planted; 2], velocity: Vec2, strike: Option<(usize, Vec2, f32)>, half_width: f32, scale: f32, dt: f32) {
    if let Some((i, to, left)) = strike {
        if feet[i].step.is_none() && left > dt {
            feet[i].step = Some(FootStep { from: feet[i].offset, to: to / scale, t: 0.0, time: left });
        }
    } else if feet.iter().all(|f| f.step.is_none()) {
        let (i, far) = (0..2).map(|i| (i, feet[i].offset.length())).fold((0, 0.0f32), |a, b| if b.1 > a.1 { b } else { a });
        let apart = 2.0 * half_width + feet[1].offset.x - feet[0].offset.x;
        if far > GATHER_AT / scale || (apart < MIN_APART && far > 0.02) {
            feet[i].step = Some(FootStep { from: feet[i].offset, to: Vec2::ZERO, t: 0.0, time: GATHER_TIME });
        }
    }
    for foot in feet.iter_mut() {
        match &mut foot.step {
            Some(st) => {
                st.t += dt;
                // Where it lifted from is on the ground: it slides back under
                // the moving body like a planted foot does.
                st.from -= velocity * dt;
                let u = (st.t / st.time).min(1.0);
                let u = u * u * (3.0 - 2.0 * u);
                foot.offset = st.from.lerp(st.to, u);
                if st.t >= st.time {
                    foot.step = None;
                }
            }
            None => foot.offset -= velocity * dt,
        }
    }
}

/// A leg in the stance pose (pelvis frame, model units), for reaching a
/// foot to an offset spot.
struct Leg {
    hip: Vec3,
    hip_rot: Quat,
    shin_rot: Quat,
    knee: Vec3,
    sole: Vec3,
    thigh: f32,
    shin: f32,
}

impl Leg {
    fn stance(r: &Rig, side: f32, splay: f32, flex: f32, knee: f32) -> Self {
        let hip = Vec3::new(r.hip_x * side, -0.02, 0.0);
        let hip_rot = Quat::from_rotation_z(splay * side) * Quat::from_rotation_x(flex);
        // The knee undoes the splay and flex: the shin only leans by the bend.
        let shin_rot = Quat::from_rotation_x(flex - knee);
        let kn = hip + hip_rot * Vec3::NEG_Y * r.thigh;
        Self { hip, hip_rot, shin_rot, knee: kn, sole: kn + shin_rot * Vec3::NEG_Y * r.shin, thigh: r.thigh, shin: r.shin }
    }

    /// How far the hips must drop for the foot to reach `offset` (body
    /// frame, x right, y forward) with the stance's knee bend.
    fn drop_for(&self, offset: Vec2) -> f32 {
        let leg = self.sole - self.hip;
        let flat = Vec2::new(leg.x + offset.x, leg.z - offset.y).length();
        let len = leg.length();
        (-leg.y) - (len * len - flat * flat).max(0.0).sqrt()
    }

    /// Hip and knee rotations putting the sole at `target` (displacement of
    /// the sole from its stance spot, pelvis frame, + y up).
    fn reach(&self, target: Vec3) -> (Quat, Quat) {
        let (a, b) = (self.thigh, self.shin);
        let to = self.sole + target - self.hip;
        let dist = to.length().clamp(0.05, (a + b) * 0.999);
        let dir = to.normalize_or(Vec3::NEG_Y);
        let along = (a * a - b * b + dist * dist) / (2.0 * dist);
        let lift = (a * a - along * along).max(0.0).sqrt();
        // Bend the knee the way the stance does (forward, a little out):
        // the knee's offset from the hip-to-sole line, never the thigh
        // itself (with the foot far forward or back, the thigh's leftover
        // would point behind the leg and bend the knee backward).
        let rest = (self.sole - self.hip).normalize();
        let pole = (self.knee - self.hip).reject_from_normalized(rest);
        let bend = (pole - dir * pole.dot(dir)).normalize_or(Vec3::NEG_Z);
        let knee = self.hip + dir * along + bend * lift;
        let sole = self.hip + dir * dist;
        let thigh_rest = (self.knee - self.hip).normalize();
        let shin_rest = (self.sole - self.knee).normalize();
        let hip_rot = Quat::from_rotation_arc(thigh_rest, (knee - self.hip).normalize()) * self.hip_rot;
        let shin = Quat::from_rotation_arc(shin_rest, (sole - knee).normalize()) * self.shin_rot;
        (hip_rot, hip_rot.inverse() * shin)
    }
}

/// Walk cycle driven by the creature's speed, blending to a breathing idle.
#[allow(clippy::type_complexity)]
fn animate_humans(
    time: Res<Time>,
    mut humans: Query<(&mut Human, Option<&Creature>, Option<&PlayerBody>, &Transform, Option<&Armed>)>,
    mut joints: Query<&mut Transform, Without<Human>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut h, creature, body, root, armed) in &mut humans {
        let r = h.rig;
        let (velocity, strafing) = match (creature, body) {
            (Some(c), _) => (c.velocity, c.strafing),
            (None, Some(b)) => (b.velocity, false),
            _ => (Vec3::ZERO, false),
        };
        // The player crouching: the hips drop with the camera (model units).
        let crouch = body.map_or(0.0, |b| b.crouch);
        // Speed in the model's own units, so short legs patter faster.
        let speed = velocity.length() / root.scale.y.max(0.1);
        let f = armed.map_or(0.0, |a| a.fight);
        let scale = root.scale.y.max(0.1);
        // Footwork (a fighter stepping while facing its foe): no walk cycle;
        // the feet stay planted and step one at a time (`step_feet`).
        let footwork = strafing;
        let local = root.rotation.inverse() * velocity / scale;
        if footwork {
            let half_width = Leg::stance(&r, 1.0, FIGHT_SPLAY, FIGHT_HIP_FLEX, FIGHT_KNEE).sole.x;
            step_feet(&mut h.feet, Vec2::new(local.x, -local.z), armed.and_then(|a| a.footstep()), half_width, scale, dt);
        } else {
            // Walking: the feet go back under the stance.
            for foot in &mut h.feet {
                foot.offset *= (-10.0 * dt).exp();
                if foot.offset.length() < 0.002 {
                    foot.offset = Vec2::ZERO;
                }
                foot.step = None;
            }
        }
        let speed = if footwork { 0.0 } else { speed };
        h.phase = (h.phase + speed * dt * std::f32::consts::TAU / r.stride) % std::f32::consts::TAU;
        let walk = (speed / 1.2).min(1.0);
        // Which way the legs swing: the direction of travel in the body's
        // frame (forward when walking; sideways or back when a fighter steps
        // while facing its foe).
        let heading = Vec2::new(local.x, -local.z).try_normalize().unwrap_or(Vec2::Y);
        // Rotating about this axis swings the foot along the heading.
        // (Sideways swings are smaller, so the legs don't cross.)
        let swing_axis = Vec3::new(heading.y, 0.0, heading.x);
        let p = h.phase;
        let breathe = (t * 1.7 + h.seed).sin();
        // Bob in proportion to leg length.
        let bob = r.hip_height / 0.94;
        // Standing stance (blends out as the walk takes over): feet a little
        // apart (thighs angled out, shins kept vertical so the soles stay
        // flat), knees softly bent over the toes, pelvis lowered by exactly
        // what the bent legs lose so the feet stay on the ground.
        // Fighting: wider and lower.
        let st = 1.0 - walk;
        let lerp = |stand: f32, fight: f32| (stand + (fight - stand) * f) * st;
        let (splay, flex, knee) = (lerp(STANCE_SPLAY, FIGHT_SPLAY), lerp(STANCE_HIP_FLEX, FIGHT_HIP_FLEX), lerp(STANCE_KNEE, FIGHT_KNEE));
        let rest_sink = r.thigh * (1.0 - flex.cos() * splay.cos()) + r.shin * (1.0 - (knee - flex).cos());
        let mut sink = rest_sink;
        // Feet spread by footwork: lower the hips so the legs keep some bend
        // (a lunge sinks).
        let legs: [Leg; 2] = std::array::from_fn(|i| Leg::stance(&r, if i == 0 { -1.0 } else { 1.0 }, splay, flex, knee));
        let stepping = h.feet.iter().any(|ft| ft.offset != Vec2::ZERO || ft.step.is_some());
        if stepping {
            let extra = (0..2).map(|i| legs[i].drop_for(h.feet[i].offset)).fold(0.0f32, f32::max);
            sink += (extra * 0.6).min(0.14);
        }
        // Crouching: the feet stay on the ground (leg IK) under the dropped
        // hips, the walk fading into a crouched shuffle.
        let stepping = stepping || crouch > 0.005;
        sink += crouch;

        let set = |joints: &mut Query<&mut Transform, Without<Human>>, e: Entity, rot: Quat| {
            if let Ok(mut tf) = joints.get_mut(e) {
                tf.rotation = rot;
            }
        };
        if let Ok(mut tf) = joints.get_mut(h.pelvis) {
            tf.translation.y = r.hip_height - sink + bob * (-0.015 * walk + 0.035 * walk * (2.0 * p).cos().abs());
            tf.rotation = Quat::from_rotation_y(0.08 * walk * p.sin());
        }
        set(&mut joints, h.torso, Quat::from_rotation_y(-0.12 * walk * p.sin()) * Quat::from_rotation_x(0.04 * walk + 0.01 * breathe + 0.35 * crouch));
        // Idle: a slow look around.
        let look = (t * 0.31 + h.seed).sin() * 0.35 * (1.0 - walk);
        set(&mut joints, h.head, Quat::from_rotation_y(look) * Quat::from_rotation_x(-0.03 * walk));
        for i in 0..2 {
            let leg = p + i as f32 * std::f32::consts::PI;
            let side = if i == 0 { -1.0 } else { 1.0 };
            // Legs swing forward (+x rotation moves the foot toward -Z); the
            // knee folds while the leg comes through, straight when planted.
            // The stance angles the thigh out and forward; the knee undoes
            // that so the shin only leans back by the knee bend.
            if stepping {
                // Footwork: reach the foot's spot (lifted mid-step) with
                // two-bone IK from the stance pose, the hips having sunk by
                // `sink`.
                let foot = h.feet[i];
                let lift = foot.step.map_or(0.0, |st| STEP_LIFT * (std::f32::consts::PI * (st.t / st.time).min(1.0)).sin());
                let target = Vec3::new(foot.offset.x, lift + (sink - rest_sink), -foot.offset.y);
                let (hip_rot, knee_rot) = legs[i].reach(target);
                set(&mut joints, h.hips[i], hip_rot);
                set(&mut joints, h.knees[i], knee_rot);
            } else {
                set(&mut joints, h.hips[i], Quat::from_rotation_z(splay * side) * Quat::from_rotation_x(flex) * Quat::from_axis_angle(swing_axis, (0.5 - 0.25 * heading.x.abs()) * walk * leg.sin()));
                let fold = (leg + 1.2).sin().max(0.0);
                let stance_knee = Quat::from_rotation_x(-flex) * Quat::from_rotation_z(-splay * side) * Quat::from_rotation_x(flex - knee);
                set(&mut joints, h.knees[i], stance_knee * Quat::from_rotation_x(-(0.05 + 0.95 * fold) * walk - 0.03 * walk));
            }
            // Arms swing opposite to the leg on the same side.
            set(&mut joints, h.shoulders[i], Quat::from_rotation_z(r.arm_out * side) * Quat::from_rotation_x(-0.45 * walk * heading.y * leg.sin() + 0.02 * breathe));
            set(&mut joints, h.elbows[i], Quat::from_rotation_x(0.2 + 0.35 * walk));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through a strike's step only the stepping foot moves on the ground:
    /// the other stays exactly where it was planted.
    #[test]
    fn one_foot_steps_the_other_stays_planted() {
        let mut feet = [Planted::default(); 2];
        let (dt, time, by) = (1.0f32 / 60.0, 0.32f32, Vec2::new(0.35, 0.0));
        // The body moves by `by` while the right foot (1) steps.
        let (mut body, mut t) = (Vec2::ZERO, 0.0f32);
        let mut world_left = Vec::new();
        while t < time + 0.2 {
            let u = (t / time).min(1.0);
            let v = if t < time { by * 6.0 * u * (1.0 - u) / time } else { Vec2::ZERO };
            let strike = (t < time).then_some((1, by * 0.5, time - t));
            step_feet(&mut feet, v, strike, 0.2, 1.0, dt);
            body += v * dt;
            t += dt;
            world_left.push(body + feet[0].offset);
        }
        for w in &world_left {
            assert!(w.distance(world_left[0]) < 1e-4, "left foot slid: {w} vs {}", world_left[0]);
        }
        assert!(feet[1].offset.distance(by * 0.5) < 0.01, "right foot lands half a step past its spot: {}", feet[1].offset);
        assert!(feet[1].step.is_none() && feet[0].step.is_none(), "no extra steps after a single strike step");
    }

    /// Feet that have ended up crossed get gathered back.
    #[test]
    fn crossed_feet_get_gathered() {
        // The left foot dragged right, the right one left: crossing.
        let mut feet = [Planted { offset: Vec2::new(0.15, 0.1), step: None }, Planted { offset: Vec2::new(-0.12, -0.05), step: None }];
        let dt = 1.0 / 60.0;
        let mut crossed_for = 0;
        for _ in 0..120 {
            step_feet(&mut feet, Vec2::ZERO, None, 0.2, 1.0, dt);
            if 0.4 + feet[1].offset.x - feet[0].offset.x < MIN_APART {
                crossed_for += 1;
            }
        }
        assert!(crossed_for < 25, "feet stayed crossed for {crossed_for} frames");
        assert!(feet.iter().all(|f| f.step.is_none()), "settled");
    }

    /// The leg IK puts the sole on its target, and with no offset it is the
    /// stance pose.
    #[test]
    fn leg_reaches_its_target() {
        let leg = Leg::stance(&RIG, 1.0, FIGHT_SPLAY, FIGHT_HIP_FLEX, FIGHT_KNEE);
        for target in [Vec3::ZERO, Vec3::new(0.15, 0.05, -0.2), Vec3::new(-0.1, 0.05, 0.25), Vec3::new(0.0, 0.07, -0.3)] {
            let (hip, knee) = leg.reach(target);
            let kn = leg.hip + hip * Vec3::NEG_Y * RIG.thigh;
            let sole = kn + hip * knee * Vec3::NEG_Y * RIG.shin;
            assert!(sole.distance(leg.sole + target) < 1e-3, "sole {sole} for target {}", leg.sole + target);
        }
        let (hip, _) = leg.reach(Vec3::ZERO);
        assert!(hip.angle_between(leg.hip_rot) < 1e-3);
    }

    /// Wherever the foot goes (far forward, back, out, in, lifted), the knee
    /// bends forward, never backward.
    #[test]
    fn knee_never_bends_backward() {
        for side in [-1.0, 1.0] {
            let leg = Leg::stance(&RIG, side, FIGHT_SPLAY, FIGHT_HIP_FLEX, FIGHT_KNEE);
            for x in [-0.4f32, -0.2, 0.0, 0.2, 0.4] {
                for z in [-0.6f32, -0.4, -0.2, 0.0, 0.2, 0.4, 0.6] {
                    for y in [0.0f32, 0.07, 0.15] {
                        let (hip, knee) = leg.reach(Vec3::new(x, y, z));
                        let kn = leg.hip + hip * Vec3::NEG_Y * RIG.thigh;
                        let sole = kn + hip * knee * Vec3::NEG_Y * RIG.shin;
                        // Which way the knee sticks out from the hip-sole line.
                        let line = (sole - leg.hip).normalize();
                        let out = (kn - leg.hip).reject_from_normalized(line);
                        // Forward (-z) relative to the leg's own direction.
                        let ahead = Vec3::NEG_Z.reject_from_normalized(line).normalize_or_zero();
                        assert!(out.length() < 1e-3 || out.dot(ahead) > 0.0, "knee bends backward: side {side}, foot ({x}, {y}, {z}), knee out {out}");
                    }
                }
            }
        }
    }
}
