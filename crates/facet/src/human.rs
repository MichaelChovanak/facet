//! Low-poly humans: procedurally built from faceted parts (no art assets),
//! jointed as a small hierarchy, animated with a walk cycle that blends to
//! idle. Facets are 5-10 cm, finer than the terrain, same flat-shaded style.
//!
//! Several body styles share one rig so the art direction can be compared
//! side by side ([`HumanStyle`]): the original plain proportions plus four
//! cartoon takes (chibi, bean, heroic, toy).
//!
//! Rig (model faces -Z, feet at the root's origin):
//!   root ─ pelvis ─┬─ torso ─┬─ head
//!                  │         ├─ shoulder L/R ─ elbow L/R
//!                  └─ hip L/R ─ knee L/R

use bevy::prelude::*;

use crate::combat::{CombatHit, Hittable};
use crate::creature::Creature;
use crate::lowpoly::{Bulge, MeshBuilder, Rng, Tube};

/// Body style: proportions, part shapes and face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HumanStyle {
    /// The original: roughly realistic proportions, small dot eyes.
    #[default]
    Plain,
    /// Big round head (about a third of the height), stubby limbs, huge eyes, blush.
    Chibi,
    /// One egg-shaped body with the face on it, nub arms, big round feet.
    Bean,
    /// Athletic V-taper with modeled muscles (quads, calves, biceps, triceps,
    /// pecs, traps, lats), square jaw, wristbands and boots.
    Heroic,
    /// Toy figure: cylinder head, block torso, peg limbs, dot eyes and a smile.
    Toy,
}

impl HumanStyle {
    pub const ALL: [HumanStyle; 5] = [HumanStyle::Plain, HumanStyle::Chibi, HumanStyle::Bean, HumanStyle::Heroic, HumanStyle::Toy];

    pub fn name(self) -> &'static str {
        match self {
            HumanStyle::Plain => "plain",
            HumanStyle::Chibi => "chibi",
            HumanStyle::Bean => "bean",
            HumanStyle::Heroic => "heroic",
            HumanStyle::Toy => "toy",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// What covers a Heroic human's head. The default looks hide the face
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
}

impl Headgear {
    pub const ALL: [Headgear; 3] = [Headgear::Face, Headgear::KnightHelm, Headgear::RiceHat];

    pub fn name(self) -> &'static str {
        match self {
            Headgear::Face => "face",
            Headgear::KnightHelm => "helm",
            Headgear::RiceHat => "ricehat",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|h| h.name() == name)
    }
}

/// How a human looks; pick with [`HumanLook::random`] or set by hand.
#[derive(Clone, Copy, Debug)]
pub struct HumanLook {
    pub style: HumanStyle,
    pub skin: Color,
    pub hair: Color,
    pub shirt: Color,
    pub pants: Color,
    pub boots: Color,
    pub eyes: Color,
    /// Head covering (Heroic style only).
    pub headgear: Headgear,
    /// Overall scale (1.0 = the style's normal size).
    pub height: f32,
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
        Self { style: HumanStyle::Plain, skin: c(skin), hair: c(hair), shirt: c(shirt), pants: c(pants), boots: c(boots), eyes: c(eyes), headgear: rng.pick(&[Headgear::KnightHelm, Headgear::RiceHat]), height: rng.range(0.92, 1.08) }
    }

    pub fn with_style(self, style: HumanStyle) -> Self {
        Self { style, ..self }
    }

    pub fn with_headgear(self, headgear: Headgear) -> Self {
        Self { headgear, ..self }
    }

    /// Cartoon styles get punchier clothes and hair (skin is left alone).
    fn vivid(self) -> Self {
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
}

/// The materials humans draw with (vertex colors carry the look).
#[derive(Resource)]
pub struct HumanAssets {
    pub material: Handle<StandardMaterial>,
    /// Unlit, translucent black for the rice-hat shroud's fog motes.
    pub fog: Handle<StandardMaterial>,
    pub mote: Handle<Mesh>,
}

pub struct HumanPlugin;

impl Plugin for HumanPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets).add_systems(Update, (take_hits, flee, animate_humans, drift_shroud));
    }
}

fn setup_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>, mut meshes: ResMut<Assets<Mesh>>) {
    let material = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.1, ..default() });
    let fog = materials.add(StandardMaterial { base_color: Color::srgba(0.0, 0.0, 0.0, 0.86), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let mut b = MeshBuilder::new();
    b.blob(Vec3::ZERO, Vec3::ONE, 0.25, 31, Color::WHITE, |_| true);
    commands.insert_resource(HumanAssets { material, fog, mote: meshes.add(b.build()) });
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
fn take_hits(mut commands: Commands, mut hits: MessageReader<CombatHit>, mut humans: Query<&mut Creature, With<Human>>) {
    for hit in hits.read() {
        let Ok(mut c) = humans.get_mut(hit.target) else { continue };
        c.knock += hit.push_dir() * 2.5;
        commands.entity(hit.target).insert(Flee { from: hit.from, left: 4.0 });
    }
}

fn flee(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flee, &mut Creature, &Transform)>) {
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

/// Joint layout for a style (model units, before the root's scale).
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
    /// Shoulders' resting outward tilt (rad).
    arm_out: f32,
    /// Meters per stride (two steps).
    stride: f32,
    /// Style's base scale (multiplied by `HumanLook::height`).
    scale: f32,
    /// Standing height before scaling (for the hit capsule).
    height: f32,
}

fn rig(style: HumanStyle) -> Rig {
    match style {
        HumanStyle::Plain => Rig {
            hip_height: 0.94,
            torso_at: 0.07,
            head_at: 0.52,
            shoulder: Vec2::new(0.235, 0.45),
            upper_arm: 0.29,
            hip_x: 0.095,
            thigh: 0.45,
            arm_out: 0.07,
            stride: 1.5,
            scale: 1.0,
            height: 1.75,
        },
        HumanStyle::Chibi => Rig {
            hip_height: 0.36,
            torso_at: 0.05,
            head_at: 0.30,
            shoulder: Vec2::new(0.15, 0.25),
            upper_arm: 0.13,
            hip_x: 0.075,
            thigh: 0.17,
            arm_out: 0.3,
            stride: 0.75,
            scale: 1.15,
            height: 1.22,
        },
        HumanStyle::Bean => Rig {
            hip_height: 0.30,
            torso_at: 0.0,
            head_at: 0.9,
            shoulder: Vec2::new(0.27, 0.36),
            upper_arm: 0.12,
            hip_x: 0.12,
            thigh: 0.14,
            arm_out: 0.55,
            stride: 0.7,
            scale: 1.15,
            height: 1.22,
        },
        HumanStyle::Heroic => Rig {
            hip_height: 0.98,
            torso_at: 0.06,
            head_at: 0.57,
            shoulder: Vec2::new(0.255, 0.46),
            upper_arm: 0.3,
            hip_x: 0.1,
            thigh: 0.48,
            arm_out: 0.16,
            stride: 1.7,
            scale: 1.0,
            height: 1.88,
        },
        HumanStyle::Toy => Rig {
            hip_height: 0.40,
            torso_at: 0.03,
            head_at: 0.36,
            shoulder: Vec2::new(0.25, 0.28),
            upper_arm: 0.14,
            hip_x: 0.075,
            thigh: 0.19,
            arm_out: 0.08,
            stride: 0.8,
            scale: 1.5,
            height: 1.03,
        },
    }
}

/// Meshes for each body part, in joint-local space.
struct Parts {
    hips: MeshBuilder,
    torso: MeshBuilder,
    head: MeshBuilder,
    upper_arm: MeshBuilder,
    forearm: MeshBuilder,
    thigh: MeshBuilder,
    shin: MeshBuilder,
    /// Spawn drifting fog motes around the head (rice hat).
    shroud: bool,
}

const INK: Color = Color::srgb(0.07, 0.06, 0.07);
const WHITE: Color = Color::srgb(0.97, 0.97, 0.95);

/// Point on the front (-Z) of the ellipsoid (center `c`, radii `r`) at
/// offset (`x`, `y`) from its center, pushed `out` meters past the surface.
fn front(c: Vec3, r: Vec3, x: f32, y: f32, out: f32) -> Vec3 {
    let k = (1.0 - (x / r.x).powi(2) - (y / r.y).powi(2)).max(0.0).sqrt();
    c + Vec3::new(x, y, -(r.z * k + out))
}

/// Big cartoon eyes on a head ellipsoid: white, pupil, highlight.
fn big_eyes(b: &mut MeshBuilder, c: Vec3, r: Vec3, x: f32, y: f32, size: f32) {
    for side in [-1.0f32, 1.0] {
        let at = front(c, r, x * side, y, -size * 0.35);
        b.blob(at, Vec3::new(size * 0.8, size, size * 0.55), 0.0, 1, WHITE, |_| true);
        let pupil = at + Vec3::new(-0.15 * size * side, -0.12 * size, -size * 0.32);
        b.blob(pupil, Vec3::new(size * 0.52, size * 0.66, size * 0.35), 0.0, 2, INK, |_| true);
        b.blob(pupil + Vec3::new(size * 0.18, size * 0.24, -size * 0.3), Vec3::splat(size * 0.17), 0.0, 3, WHITE, |_| true);
    }
}

/// Body part meshes. `side` is the limbs' side (-1 left, +1 right) so
/// asymmetric muscles can sit on the inside or outside.
fn parts(style: HumanStyle, l: HumanLook, side: f32) -> Parts {
    let mut p = Parts {
        hips: MeshBuilder::new(),
        torso: MeshBuilder::new(),
        head: MeshBuilder::new(),
        upper_arm: MeshBuilder::new(),
        forearm: MeshBuilder::new(),
        thigh: MeshBuilder::new(),
        shin: MeshBuilder::new(),
        shroud: false,
    };
    let blush = Color::srgb(0.95, 0.52, 0.52);
    match style {
        HumanStyle::Plain => {
            p.hips.cuboid(Vec3::ZERO, Vec3::new(0.17, 0.09, 0.1), l.pants);
            p.torso.prism(Vec3::ZERO, Vec3::Y * 0.5, 0.155, 0.205, 7, 0.62, l.shirt);
            p.torso.prism(Vec3::Y * 0.47, Vec3::Y * 0.55, 0.058, 0.052, 6, 1.0, l.skin);
            let c = Vec3::Y * 0.12;
            p.head.blob(c, Vec3::new(0.105, 0.125, 0.115), 0.06, 7, l.skin, |_| true);
            p.head.blob(c + Vec3::new(0.0, 0.015, 0.012), Vec3::new(0.118, 0.13, 0.125), 0.08, 11, l.hair, |u| u.y > 0.15 || (u.z > 0.35 && u.y > -0.45));
            for x in [-0.04, 0.04] {
                p.head.cuboid(c + Vec3::new(x, 0.01, -0.108), Vec3::new(0.014, 0.01, 0.006), Color::srgb(0.08, 0.07, 0.07));
            }
            p.upper_arm.prism(Vec3::ZERO, Vec3::Y * -0.29, 0.058, 0.048, 6, 1.0, l.shirt);
            p.forearm.prism(Vec3::ZERO, Vec3::Y * -0.25, 0.046, 0.038, 6, 1.0, l.skin);
            p.forearm.blob(Vec3::Y * -0.29, Vec3::new(0.04, 0.055, 0.03), 0.05, 3, l.skin, |_| true);
            p.thigh.prism(Vec3::ZERO, Vec3::Y * -0.45, 0.085, 0.064, 7, 1.0, l.pants);
            p.shin.prism(Vec3::ZERO, Vec3::Y * -0.41, 0.062, 0.05, 7, 1.0, l.pants);
            p.shin.cuboid(Vec3::new(0.0, -0.45, -0.04), Vec3::new(0.055, 0.04, 0.115), l.boots);
        }
        HumanStyle::Chibi => {
            p.hips.blob(Vec3::Y * 0.01, Vec3::new(0.13, 0.08, 0.1), 0.04, 4, l.pants, |_| true);
            // Round little body, wider at the bottom.
            p.torso.blob(Vec3::Y * 0.13, Vec3::new(0.15, 0.17, 0.12), 0.04, 5, l.shirt, |_| true);
            p.torso.prism(Vec3::Y * 0.26, Vec3::Y * 0.33, 0.045, 0.045, 6, 1.0, l.skin);
            // Huge head.
            let (c, r) = (Vec3::Y * 0.2, Vec3::new(0.25, 0.23, 0.23));
            p.head.blob(c, r, 0.03, 7, l.skin, |_| true);
            // Hair: a cap with a fringe swept over the forehead.
            p.head.blob(c + Vec3::new(0.0, 0.025, 0.015), r * Vec3::new(1.07, 1.06, 1.07), 0.1, 11, l.hair, |u| u.y > 0.3 || (u.z > 0.2 && u.y > -0.55));
            p.head.blob(front(c, r, 0.07, 0.15, 0.0) + Vec3::Z * 0.02, Vec3::new(0.11, 0.05, 0.06), 0.1, 12, l.hair, |_| true);
            big_eyes(&mut p.head, c, r, 0.09, -0.02, 0.05);
            for side in [-1.0f32, 1.0] {
                p.head.blob(front(c, r, 0.15 * side, -0.09, -0.012), Vec3::new(0.035, 0.018, 0.012), 0.0, 4, blush, |_| true);
            }
            for (i, x) in [-0.03f32, -0.015, 0.0, 0.015, 0.03].into_iter().enumerate() {
                let y = -0.115 - 0.008 * (2.0 - (i as f32 - 2.0).abs());
                p.head.cuboid(front(c, r, x, y, -0.004), Vec3::new(0.01, 0.006, 0.006), INK);
            }
            p.upper_arm.prism(Vec3::ZERO, Vec3::Y * -0.13, 0.045, 0.04, 6, 1.0, l.shirt);
            p.forearm.prism(Vec3::ZERO, Vec3::Y * -0.08, 0.038, 0.034, 6, 1.0, l.skin);
            p.forearm.blob(Vec3::Y * -0.12, Vec3::new(0.05, 0.055, 0.045), 0.05, 3, l.skin, |_| true);
            p.thigh.prism(Vec3::ZERO, Vec3::Y * -0.17, 0.065, 0.058, 6, 1.0, l.pants);
            p.shin.prism(Vec3::ZERO, Vec3::Y * -0.13, 0.056, 0.05, 6, 1.0, l.pants);
            p.shin.blob(Vec3::new(0.0, -0.15, -0.025), Vec3::new(0.07, 0.05, 0.1), 0.04, 5, l.boots, |_| true);
        }
        HumanStyle::Bean => {
            p.hips.blob(Vec3::ZERO, Vec3::new(0.16, 0.06, 0.12), 0.03, 4, l.pants, |_| true);
            // One egg: skin on top, clothes below (same seed, split by height).
            let (c, r) = (Vec3::Y * 0.40, Vec3::new(0.30, 0.48, 0.28));
            p.torso.blob(c, r, 0.03, 9, l.skin, |u| u.y > 0.12);
            p.torso.blob(c, r, 0.03, 9, l.shirt, |u| u.y <= 0.12);
            big_eyes(&mut p.torso, c, r, 0.1, 0.24, 0.055);
            // A wide smile.
            for (i, x) in [-0.06f32, -0.03, 0.0, 0.03, 0.06].into_iter().enumerate() {
                let y = 0.13 - 0.012 * (2.0 - (i as f32 - 2.0).abs());
                p.torso.cuboid(front(c, r, x, y, -0.004), Vec3::new(0.017, 0.007, 0.006), INK);
            }
            for side in [-1.0f32, 1.0] {
                p.torso.blob(front(c, r, 0.19 * side, 0.15, -0.012), Vec3::new(0.035, 0.02, 0.012), 0.0, 4, blush, |_| true);
            }
            // Head joint carries a beanie with a pom-pom.
            let top = c.y + r.y - 0.9;
            p.head.blob(Vec3::Y * (top - 0.1), Vec3::new(0.2, 0.15, 0.19), 0.06, 13, l.hair, |u| u.y > -0.1);
            p.head.prism(Vec3::Y * (top - 0.14), Vec3::Y * (top - 0.08), 0.215, 0.21, 9, 0.95, l.shirt);
            p.head.blob(Vec3::Y * (top + 0.06), Vec3::splat(0.045), 0.1, 14, WHITE, |_| true);
            p.upper_arm.prism(Vec3::ZERO, Vec3::Y * -0.12, 0.05, 0.045, 6, 1.0, l.shirt);
            p.forearm.blob(Vec3::Y * -0.06, Vec3::new(0.058, 0.07, 0.05), 0.05, 3, l.skin, |_| true);
            p.thigh.prism(Vec3::ZERO, Vec3::Y * -0.14, 0.065, 0.06, 6, 1.0, l.pants);
            p.shin.prism(Vec3::ZERO, Vec3::Y * -0.11, 0.06, 0.055, 6, 1.0, l.pants);
            p.shin.blob(Vec3::new(0.0, -0.13, -0.035), Vec3::new(0.085, 0.055, 0.12), 0.04, 5, l.boots, |_| true);
        }
        HumanStyle::Heroic => {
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
                &[(0.0, 0.06), (0.07, 0.1), (0.15, 0.122), (0.25, 0.136), (0.4, 0.146), (0.6, 0.15), (1.0, 0.136)],
                &[
                    // Glutes: two round masses with a soft groove between.
                    Bulge::new((0.0, 0.33, 0.7), Vec3::new(0.5, 0.0, 1.0), 0.62, 0.05),
                    Bulge::new((0.0, 0.33, 0.7), Vec3::new(-0.5, 0.0, 1.0), 0.62, 0.05),
                ],
                |_| l.pants,
            );
            let band = Tube { a: Vec3::Y * 0.035, b: Vec3::Y * 0.095, squash: 0.7, radius: &[(0.0, 0.146), (1.0, 0.143)], bulges: &[] };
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
            p.torso.limb(
                Vec3::ZERO,
                Vec3::Y * 0.54,
                9,
                12,
                0.62,
                &[(0.0, 0.135), (0.3, 0.15), (0.65, 0.2), (0.85, 0.215), (1.0, 0.13)],
                &torso_muscles,
                |_| l.shirt,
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
                // Starts wide and sunk inside the pelvis, so the leg grows
                // out of the hip and under the glute with no pinch.
                Vec3::Y * 0.1,
                Vec3::Y * -0.48,
                14,
                12,
                1.0,
                &[(0.0, 0.09), (0.18, 0.092), (0.32, 0.088), (0.64, 0.07), (0.87, 0.06), (1.0, 0.06)],
                &[
                    // Fullness at the back top, blending up into the glute,
                    // and at the outer hip.
                    Bulge::new((0.0, 0.17, 0.4), back + out * 0.25, 0.9, 0.035),
                    Bulge::new((0.0, 0.15, 0.36), out, 0.8, 0.016),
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
        }
        HumanStyle::Toy => {
            p.hips.cuboid(Vec3::Y * 0.0, Vec3::new(0.15, 0.06, 0.08), l.pants);
            // Block torso, slightly wider at the shoulders.
            p.torso.prism(Vec3::ZERO, Vec3::Y * 0.32, 0.17, 0.2, 4, 0.5, l.shirt);
            p.torso.prism(Vec3::Y * 0.31, Vec3::Y * 0.36, 0.05, 0.05, 8, 1.0, l.skin);
            // Cylinder head, helmet hair, dot eyes and a smile.
            p.head.prism(Vec3::ZERO, Vec3::Y * 0.2, 0.105, 0.105, 12, 1.0, l.skin);
            p.head.prism(Vec3::Y * 0.12, Vec3::Y * 0.235, 0.118, 0.11, 12, 1.0, l.hair);
            p.head.prism(Vec3::new(0.0, 0.03, 0.03), Vec3::new(0.0, 0.14, 0.03), 0.1, 0.11, 12, 1.0, l.hair);
            for x in [-0.04, 0.04] {
                p.head.blob(Vec3::new(x, 0.1, -0.103), Vec3::new(0.014, 0.016, 0.008), 0.0, 1, INK, |_| true);
            }
            for (i, x) in [-0.035f32, -0.018, 0.0, 0.018, 0.035].into_iter().enumerate() {
                let y = 0.055 - 0.008 * (2.0 - (i as f32 - 2.0).abs());
                let z = -(0.105f32.powi(2) - x * x).sqrt() - 0.002;
                p.head.cuboid(Vec3::new(x, y, z), Vec3::new(0.011, 0.004, 0.004), INK);
            }
            p.upper_arm.prism(Vec3::ZERO, Vec3::Y * -0.14, 0.05, 0.045, 8, 1.0, l.shirt);
            p.forearm.prism(Vec3::ZERO, Vec3::Y * -0.12, 0.045, 0.042, 8, 1.0, l.shirt);
            p.forearm.blob(Vec3::Y * -0.16, Vec3::new(0.05, 0.05, 0.05), 0.0, 3, l.skin, |_| true);
            p.thigh.prism(Vec3::ZERO, Vec3::Y * -0.19, 0.075, 0.07, 4, 0.8, l.pants);
            p.shin.prism(Vec3::ZERO, Vec3::Y * -0.17, 0.07, 0.07, 4, 0.8, l.pants);
            p.shin.cuboid(Vec3::new(0.0, -0.19, -0.03), Vec3::new(0.06, 0.025, 0.09), l.pants);
        }
    }
    p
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
    let style = look.style;
    let look = if style == HumanStyle::Plain { look } else { look.vivid() };
    let r = rig(style);
    let material = &assets.material;
    let mut mesh = |b: MeshBuilder| (Mesh3d(meshes.add(b.build())), MeshMaterial3d(material.clone()));
    let left = parts(style, look, -1.0);
    let shroud = left.shroud;
    let right = parts(style, look, 1.0);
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
        ))
        .id();
    let pelvis = joint(commands, root, Vec3::Y * r.hip_height, hips_mesh);
    let torso = joint(commands, pelvis, Vec3::Y * r.torso_at, torso_mesh);
    let head = joint(commands, torso, Vec3::Y * r.head_at, head_mesh);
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
    commands.entity(root).insert(Human { phase: 0.0, pelvis, torso, head, shoulders, elbows, hips, knees, seed: seed as f32 * 0.618, rig: r });
    root
}

/// Walk cycle driven by the creature's speed, blending to a breathing idle.
fn animate_humans(time: Res<Time>, mut humans: Query<(&mut Human, &Creature, &Transform)>, mut joints: Query<&mut Transform, Without<Human>>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut h, c, root) in &mut humans {
        let r = h.rig;
        // Speed in the model's own units, so short legs patter faster.
        let speed = c.velocity.length() / root.scale.y.max(0.1);
        h.phase = (h.phase + speed * dt * std::f32::consts::TAU / r.stride) % std::f32::consts::TAU;
        let walk = (speed / 1.2).min(1.0);
        let p = h.phase;
        let breathe = (t * 1.7 + h.seed).sin();
        // Bob in proportion to leg length.
        let bob = r.hip_height / 0.94;

        let set = |joints: &mut Query<&mut Transform, Without<Human>>, e: Entity, rot: Quat| {
            if let Ok(mut tf) = joints.get_mut(e) {
                tf.rotation = rot;
            }
        };
        if let Ok(mut tf) = joints.get_mut(h.pelvis) {
            tf.translation.y = r.hip_height + bob * (-0.015 * walk + 0.035 * walk * (2.0 * p).cos().abs());
            tf.rotation = Quat::from_rotation_y(0.08 * walk * p.sin());
        }
        set(&mut joints, h.torso, Quat::from_rotation_y(-0.12 * walk * p.sin()) * Quat::from_rotation_x(0.04 * walk + 0.01 * breathe));
        // Idle: a slow look around.
        let look = (t * 0.31 + h.seed).sin() * 0.35 * (1.0 - walk);
        set(&mut joints, h.head, Quat::from_rotation_y(look) * Quat::from_rotation_x(-0.03 * walk));
        for i in 0..2 {
            let leg = p + i as f32 * std::f32::consts::PI;
            // Legs swing forward (+x rotation moves the foot toward -Z); the
            // knee folds while the leg comes through, straight when planted.
            set(&mut joints, h.hips[i], Quat::from_rotation_x(0.5 * walk * leg.sin()));
            let fold = (leg + 1.2).sin().max(0.0);
            set(&mut joints, h.knees[i], Quat::from_rotation_x(-(0.05 + 0.95 * fold) * walk - 0.03));
            // Arms swing opposite to the leg on the same side.
            let side = if i == 0 { -1.0 } else { 1.0 };
            set(&mut joints, h.shoulders[i], Quat::from_rotation_z(r.arm_out * side) * Quat::from_rotation_x(-0.45 * walk * leg.sin() + 0.02 * breathe));
            set(&mut joints, h.elbows[i], Quat::from_rotation_x(0.2 + 0.35 * walk));
        }
    }
}
