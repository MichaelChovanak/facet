//! First-person melee and archery, ported from ABYSS
//! (`~/code/2026-03-10-claude-project`): you hold the weapon in a hand you
//! steer with the mouse.
//!
//! - **Hand.** `Combat::hand_offset` is the hand's (right, up) offset in
//!   camera space, shown as the dot in the crosshair ring. Mouse motion moves
//!   it (in sub-steps, so fast flicks stay smooth) and a spring pulls it back
//!   past the weapon's radius. While a weapon is engaged the camera turns at
//!   only `ENGAGED_LOOK_SCALE`, so mouse travel goes into the hand. A and D
//!   (strafing) also drift the elbow.
//! - **Sword.** Idle, the blade points toward the dot (0→90° off straight
//!   ahead as the dot goes 0→`HAND_MAX_RADIUS`). Hold LMB to grip: the blade's
//!   angle locks in the hand, the hand's range grows, and you swing it by
//!   moving the mouse; the blade stays rigid in the hand as the forearm turns
//!   (parallel transport). Anything the hand or blade passes close to is hit,
//!   once per grip, harder the faster the blade moves (`Combat::pace`); a
//!   grip is one slash, spent once it has landed and slows or turns back.
//!   Release eases it back to idle. A full-length swing that
//!   connects as the hand crosses the inner circle is a technique crit
//!   (×1.5; the ring turns green when it's set up).
//! - **Spear.** Hold LMB and drag the dot outward: the spear pulls back with
//!   it. Release outside the center dot to thrust (the dot snaps back to the
//!   center as the spear drives forward); inside, the attack is cancelled.
//!   Holding through recovery charges again.
//! - **Fists.** LMB is the left fist, RMB the right; each works like the
//!   spear. Hold to store strength (the fist winds back), release to punch:
//!   longer hits harder and carries a little further. The dot picks the
//!   punch: inside the ring, a jab straight at the crosshair (longest reach,
//!   least damage, one target, a small round dent); outside, a hook (dot
//!   across the body) or backhand (dot on the fist's side) that sweeps a
//!   cone toward the dot (hardest, shortest, everything in it, an arc
//!   scooped out). The reach is short (`FIST_REACH`: you have to be right
//!   in front of the target) unless INT projects it.
//! - **Bow.** Hold LMB to draw, release to loose an arrow whose speed and
//!   damage scale with the draw; it arcs under gravity.
//!
//! Strikes also reach the world: a sword blade that meets terrain carves a
//! mark along its motion and bounces back; a spear punctures it; arrows
//! stick in it.
//!
//! - **Slash force.** While a slash is gripped its force flies from the
//!   steel out along the aim ray, the line from the eye through the hand
//!   dot (`Combat::aim_ray`), so it lands where the dot is on screen. It is
//!   full strength out to `Combat::reach` (longer with INT), then weakens
//!   to nothing over `Combat::fade`. Where the ray meets terrain it ploughs
//!   a groove (`Stroke`) that follows the dot as you swing: narrow at the
//!   start, swelling to its full STR width, as deep as the strength there,
//!   and running on a little past the end of the swing to a point. What
//!   the ray sweeps across is hit, weaker with distance: anywhere on a
//!   body's capsule (`force_meets`), so wherever the trail crosses a body,
//!   it's hit. Both land once the force has flown that far
//!   (`WAVE_SPEED`). A ring (`aim_marker`) shows where the ray meets a
//!   surface in range, and a gold ring every body a slash would hit now.

use std::collections::VecDeque;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::human::HumanAssets;
use crate::lowpoly::{MeshBuilder, Rng, hash};
use crate::debris::Gust;
use crate::player::{FirstPerson, FirstPersonCamera};
use crate::query::{Brush, Shape};
use crate::slash::Groove;
use crate::terrain::{Terrain, TerrainSet};

// ── Hand / arm ─────────────────────────────────────────────────────────────
/// Hand travel (m) per pixel of mouse motion.
pub const HAND_SENSITIVITY: f32 = 0.001;
/// Mouse motion is applied in this many sub-steps per frame.
const PRECISION_SUBS: u32 = 6;
/// Spring rate pulling the hand back inside its radius (per second).
const HAND_SPRING: f32 = 5.0;
/// Camera sensitivity multiplier while a weapon is engaged.
pub const ENGAGED_LOOK_SCALE: f32 = 0.35;
/// Elbow drift while A / D are held (rad/s) and its clamp.
const ELBOW_DRIFT_SPEED: f32 = 5.0;
const ELBOW_MAX_ANGLE: f32 = 1.2;
const BASE_ATTACK: f32 = 15.0;
const CRIT_CHANCE: f32 = 0.10;

// ── Sword ──────────────────────────────────────────────────────────────────
/// Hand radius while idle (also the inner "technique" circle).
pub const HAND_MAX_RADIUS: f32 = 0.22;
/// Hand radius while gripping (the full swing arc).
pub const HAND_MAX_RADIUS_GRIPPED: f32 = 0.55;
/// The blade's length (m): a slash's reach at average INT.
pub const SWORD_LENGTH: f32 = 1.0;
const SWORD_RETURN_TIME: f32 = 0.18;
const SWING_HIT_RADIUS: f32 = 0.90;
/// Reach around the blade itself (beyond the target's own radius).
const BLADE_HIT_MARGIN: f32 = 0.25;
/// How fast a slash's force flies out past the steel (m/s).
const WAVE_SPEED: f32 = 30.0;
/// At most this many slash cuts land in one frame (each can be a big edit).
const CUTS_PER_FRAME: usize = 2;
/// Weaker than this, a slash's force does nothing.
const MIN_STRENGTH: f32 = 0.08;
/// A slash groove's half-width and depth (m) at full width and strength
/// and average STR; both scale with `carve`.
const GROOVE_HALF_WIDTH: f32 = 0.15;
const GROOVE_DEPTH: f32 = 0.28;
/// A slash swells to full width over the first this-many radians its aim
/// turns through after the grip (so whatever it reaches mid-swing is cut
/// full width)...
const GROOVE_RAMP: f32 = 0.12;
/// ...and its groove runs on past the swing's end for this many half-widths,
/// tapering away.
const GROOVE_TAIL: f32 = 3.0;
/// Hand-dot offset (m) → aim ray slope (camera space). The demo sets it to
/// match where it draws the dot; this is the dot at 75° FOV, 1080p.
const DOT_SCALE: f32 = 0.0775;
/// Seconds of hand history kept for the technique crit.
pub const TECHNIQUE_WINDOW: f32 = 0.40;
const TECHNIQUE_SWING_THRESHOLD: f32 = 0.16;
const TECHNIQUE_HIT_WINDOW: f32 = 0.05;
const PARRY_BOUNCE_DURATION: f32 = 0.30;
const PARRY_BOUNCE_DIST: f32 = 0.30;
/// A slash's force comes from its speed: how fast the blade's tip moves
/// (m/s, relative to the eye, so running doesn't count). Slower than
/// `SLASH_MIN_SPEED` it does nothing; by `SLASH_FULL_SPEED` (a brisk swing)
/// it's at full strength, and no faster swing does more.
const SLASH_MIN_SPEED: f32 = 1.2;
const SLASH_FULL_SPEED: f32 = 3.0;
/// The tip's speed is smoothed over about this long (s).
const SLASH_SPEED_SMOOTH: f32 = 0.05;
/// A slash is one swing: once it has cut or hit and slows to nothing, or its
/// aim has swept this far (rad), its force is spent until the grip is let go.
const SLASH_MAX_TURN: f32 = std::f32::consts::PI;

// ── Spear ──────────────────────────────────────────────────────────────────
const SPEAR_LENGTH: f32 = 1.50;
const SPEAR_MAX_PULLBACK: f32 = 0.70;
const SPEAR_THRUST_DIST: f32 = 0.70;
const SPEAR_HIT_RADIUS: f32 = 0.22;
pub const SPEAR_IDLE_RADIUS: f32 = 0.06;
const SPEAR_CHARGE_RADIUS: f32 = 0.50;
const SPEAR_THRUST_TIME: f32 = 0.14;
const SPEAR_LINGER_TIME: f32 = 0.08;
const SPEAR_RECOVER_TIME: f32 = 0.25;

// ── Spear thrusts ──────────────────────────────────────────────────────────
/// Sizes for a stab (the spear's; the sword only slashes).
#[derive(Clone, Copy, Debug)]
struct StabSpec {
    length: f32,
    /// Releasing inside this radius cancels; dragging beyond it pulls back.
    idle_radius: f32,
    /// Dragging the dot out to here pulls all the way back.
    charge_radius: f32,
    max_pullback: f32,
    thrust_dist: f32,
    hit_radius: f32,
}

const SPEAR_STAB: StabSpec = StabSpec {
    length: SPEAR_LENGTH,
    idle_radius: SPEAR_IDLE_RADIUS,
    charge_radius: SPEAR_CHARGE_RADIUS,
    max_pullback: SPEAR_MAX_PULLBACK,
    thrust_dist: SPEAR_THRUST_DIST,
    hit_radius: SPEAR_HIT_RADIUS,
};

// ── Fists ──────────────────────────────────────────────────────────────────
/// How far a punch reaches from the eye (m) at average INT: right up to
/// the target. INT projects it like a slash (`Combat::reach`).
const FIST_REACH: f32 = 0.9;
/// How far the fist itself travels out from the eye.
const FIST_EXTEND: f32 = 0.62;
/// Holding this long stores a punch's full strength (and winds it all the
/// way back)...
const FIST_CHARGE_TIME: f32 = 0.9;
/// ...from this much of it on a tap.
const FIST_TAP: f32 = 0.4;
/// A full charge also carries a punch this much further.
const FIST_CHARGE_REACH: f32 = 0.25;
const FIST_THRUST_TIME: f32 = 0.09;
/// A hook's (or backhand's) sweep takes longer.
const FIST_HOOK_TIME: f32 = 0.15;
const FIST_LINGER_TIME: f32 = 0.05;
const FIST_RECOVER_TIME: f32 = 0.16;
/// A jab lands once the fist is this far out.
const FIST_CONTACT: f32 = 0.7;
/// Damage at full charge, relative to a sword blow: a jab, a hook.
const JAB_DAMAGE: f32 = 0.5;
const HOOK_DAMAGE: f32 = 0.85;
/// Reach, relative to `FIST_REACH`: a jab carries a little further, a hook
/// barely past the fist.
const JAB_REACH: f32 = 1.15;
const HOOK_REACH: f32 = 0.8;
/// A hook's cone: how far (rad) it sweeps to each side of the crosshair,
/// and how far it spreads out of its plane.
const HOOK_SPREAD: f32 = 0.75;
const HOOK_THICKNESS: f32 = 0.3;
/// Rays a hook casts across its cone into terrain.
const HOOK_RAYS: usize = 9;
/// A hook's scoop half-width (m) at full strength and average STR.
const HOOK_SCOOP: f32 = 0.15;
/// The fist's arc through a hook (rad to each side).
const HOOK_ARC: f32 = 1.0;
/// Reach around the jab's line (beyond the target's own radius).
const FIST_HIT_MARGIN: f32 = 0.15;
/// A jab's crater radius (m) at full strength and average STR.
const FIST_CRATER: f32 = 0.17;

// ── Bow ────────────────────────────────────────────────────────────────────
/// While drawing, dragging the dot out to this radius pulls the string fully back.
const BOW_CHARGE_RADIUS: f32 = 0.40;
/// String tension: the dot is pulled back toward center at this rate (1/s)
/// while drawing, so only a quick flick reaches a full draw.
const BOW_TENSION: f32 = 4.0;
/// Aim error per m/s of hand motion at the moment of release (rad).
const BOW_WOBBLE: f32 = 0.06;
const BOW_MAX_WOBBLE: f32 = 0.2;
const BOW_MIN_CHARGE: f32 = 0.20;
const BOW_COOLDOWN: f32 = 0.40;
const BOW_IDLE_RADIUS: f32 = 0.04;
const ARROW_SPEED_MIN: f32 = 8.0;
const ARROW_SPEED_MAX: f32 = 24.0;
const ARROW_GRAVITY: f32 = 12.0;
const ARROW_LIFETIME: f32 = 3.0;
const ARROW_HIT_RADIUS: f32 = 0.40;
/// How long an arrow stays stuck in terrain.
const ARROW_STUCK_TIME: f32 = 8.0;
/// How far back the string pulls at full draw (m).
const BOW_PULL: f32 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeaponKind {
    #[default]
    Sword,
    Spear,
    Bow,
    Fists,
}

/// What a sword or spear is made of. A wooden one (a branch, crafted from
/// a little wood) swings the same but hits softer and carves less.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Grade {
    #[default]
    Steel,
    Wood,
}

impl Grade {
    /// Damage multiplier (on top of STR).
    pub fn damage(self) -> f32 {
        match self {
            Grade::Steel => 1.0,
            Grade::Wood => 0.6,
        }
    }

    /// Mark-size multiplier (on top of STR).
    pub fn carve(self) -> f32 {
        match self {
            Grade::Steel => 1.0,
            Grade::Wood => 0.85,
        }
    }

    /// How much of rock's toughness it cuts through (`Terrain::bite`).
    pub fn bite(self) -> f32 {
        match self {
            Grade::Steel => 0.8,
            Grade::Wood => 0.5,
        }
    }
}

/// Which punch a fist throws, from where the dot is when it's let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PunchKind {
    /// Dot inside the ring: straight out at the crosshair.
    #[default]
    Jab,
    /// Dot outside, across the body: the fist swings round toward it.
    Hook,
    /// Dot outside, on the fist's own side: it sweeps out toward it.
    Backhand,
}

/// One fist: the same stages as a spear thrust.
#[derive(Clone, Copy, Debug)]
pub struct Fist {
    pub phase: StabPhase,
    /// Where it is: 0 = guard, 1 = fully out (or round), below 0 = wound back.
    pub out: f32,
    pub kind: PunchKind,
    /// Which way (screen, unit) a hook or backhand sweeps.
    sweep: Vec2,
    /// Its button, last frame.
    held: bool,
    /// Seconds held so far, and the strength stored (0..1).
    winding: f32,
    wind: f32,
    /// Thrust / recovery progress, or linger time left.
    timer: f32,
    /// `out` when the thrust or recovery began.
    from: f32,
    /// This punch's strength (a tap .. a full charge).
    power: f32,
    struck: bool,
    /// Where the dot was (in ring radii, at most 2) while it wound: the
    /// wind-up leans with it. Kept through the punch.
    lean: Vec2,
}

impl Default for Fist {
    fn default() -> Self {
        Self { phase: StabPhase::Idle, out: 0.0, kind: PunchKind::Jab, sweep: Vec2::X, held: false, winding: 0.0, wind: 0.0, timer: 0.0, from: 0.0, power: 0.0, struck: false, lean: Vec2::ZERO }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingPhase {
    Idle,
    /// LMB held: blade angle locked in the hand, hits active.
    Active,
    /// The blade was knocked back (parried / struck terrain): input ignored.
    ParryRecovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StabPhase {
    Idle,
    /// LMB held: dragging the dot out pulls the spear back.
    Charging,
    /// Released outside the center dot: the thrust animates forward.
    Thrusting,
    /// Held at full extension for a moment.
    Linger,
    Recovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BowPhase {
    Idle,
    Drawing,
    Cooldown,
}

/// Overrides the mouse and LMB for scripted tests and screenshots.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScriptedInput {
    /// Mouse motion this frame, in pixels (screen y down).
    pub mouse: Vec2,
    pub lmb: bool,
    pub rmb: bool,
}

/// One frame of weapon input, the same for the player and for AI wielders:
/// what the mouse did (pixels, screen y down), whether LMB / RMB are held
/// (RMB only matters to fists), and strafing (-1 left .. 1 right, drifts
/// the elbow).
#[derive(Clone, Copy, Debug, Default)]
pub struct WieldInput {
    pub mouse: Vec2,
    pub lmb: bool,
    pub rmb: bool,
    pub strafe: f32,
}

/// Something a weapon could hit this frame (a snapshot of a `Hittable`).
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub entity: Entity,
    pub feet: Vec3,
    pub hittable: Hittable,
}

/// What a weapon step can affect: terrain, targets (never its `owner`), and
/// where to put the hits and arrows it produces.
pub struct Strikes<'a> {
    pub terrain: &'a mut Terrain,
    pub targets: &'a [Target],
    pub owner: Option<Entity>,
    pub hits: &'a mut Vec<CombatHit>,
    /// Arrows to spawn: (position, velocity, damage, drawn to full charge).
    pub arrows: &'a mut Vec<(Vec3, Vec3, f32, bool)>,
}

/// Worth attacking: armed humans go after these (slimes, training dummies).
#[derive(Component, Clone, Copy, Default)]
pub struct Foe;

/// What a slash's force carries out to where it lands.
#[derive(Clone, Copy, Debug)]
enum Landing {
    Hit(CombatHit),
    Cut(Shape),
    /// A punch's air bursting out where it lands: (where, its direction,
    /// how big).
    Puff(Vec3, Vec3, f32),
}

/// A point the aim ray ploughed through: on the surface, with the groove's
/// size there.
#[derive(Clone, Copy, Debug)]
struct Furrow {
    at: Vec3,
    normal: Vec3,
    /// Which way the force flew in (into the surface).
    into: Vec3,
    half_width: f32,
    depth: f32,
    /// How far the force flies to get here (m from the hand).
    d: f32,
}

/// The groove a gripped slash is ploughing.
#[derive(Clone, Copy, Debug, Default)]
struct Stroke {
    /// Where it was last cut to.
    last: Option<Furrow>,
    /// The latest point it reached, not yet cut to (cuts go in stretches).
    pending: Option<Furrow>,
    /// Which way it was last running (along the surface).
    along: Vec3,
}

/// One wielder's weapon state: the player's is the `Combat` resource; armed
/// humans each carry one (`armed::Armed`). Both advance it with
/// [`Combat::step`], so a swing is the same motion whoever makes it.
#[derive(Resource, Clone)]
pub struct Combat {
    /// Weapon out (the demo toggles this; build tools are off while it's on).
    pub enabled: bool,
    pub weapon: WeaponKind,
    /// Damage multiplier (the wielder's STR, see `stats`).
    pub power: f32,
    /// Size multiplier on the marks strikes carve (the wielder's STR).
    pub carve: f32,
    /// How far blows reach and arrows fly, a multiplier (the wielder's INT).
    pub extent: f32,
    /// The hand's (right, up) offset in camera space, meters.
    pub hand_offset: Vec2,
    pub elbow_angle: f32,
    /// Recent (time, hand_offset) samples, newest last.
    pub history: VecDeque<(f32, Vec2)>,
    pub time: f32,
    pub script: Option<ScriptedInput>,

    pub swing: SwingPhase,
    /// Blade direction locked in camera space while gripping.
    locked_sword: Option<Vec3>,
    forearm_prev: Vec3,
    return_rot: Quat,
    return_blend: f32,
    parry_timer: f32,
    bounce_start: Vec2,
    bounce_end: Vec2,

    pub stab: StabPhase,
    /// Spear grip slide along the view: negative = pulled back, positive = thrust.
    pub spear_z: f32,
    thrust_timer: f32,
    thrust_start_offset: Vec2,
    thrust_start_z: f32,
    recovery_start_z: f32,

    pub bow: BowPhase,
    /// Draw, 0..1.
    pub charge: f32,
    bow_cooldown: f32,

    hit: Vec<Entity>,
    struck_terrain: bool,
    prev_tip: Option<Vec3>,
    /// The gripped blade's tip relative to the eye last frame, and its
    /// (smoothed) velocity (m/s): a slash's strength comes from its speed,
    /// and turning back goes through zero.
    prev_reach: Option<Vec3>,
    swing_velocity: Vec3,
    /// This grip's slash has run its course (slowed after cutting, or swept
    /// as far as a swing goes): nothing more until it's let go.
    pub spent: bool,
    /// The (projected) blade this frame and last, world (hand, tip), while
    /// a slash is gripped: what effects draw the slash along.
    pub swept: Option<(Vec3, Vec3)>,
    pub prev_swept: Option<(Vec3, Vec3)>,
    /// How strong the slash's force still is where `swept` ends, this
    /// frame and last (0..1): the trail thins to match.
    pub force: f32,
    pub prev_force: f32,
    /// Aim ray slope per m of hand offset (`DOT_SCALE`; the demo keeps it
    /// matched to the dot it draws).
    pub dot_scale: f32,
    /// The groove this grip is ploughing.
    stroke: Stroke,
    /// How far (rad) the aim has turned since the grip, and its last direction.
    turned: f32,
    prev_aim: Option<Vec3>,
    /// Blows and cuts the slash's force is still carrying out: (seconds
    /// until it gets there, what lands).
    in_flight: Vec<(f32, Landing)>,
    /// Punches' air to blow out (`send_gusts`).
    pub gusts: Vec<Gust>,
    lmb_prev: bool,
    /// Left and right fists.
    pub fists: [Fist; 2],
    /// What the sword / spear is made of (`apply_stats` scales `power` and
    /// `carve` by it; kept across `equip`).
    pub grade: Grade,
    /// The trail this grip's slash is drawing (`slash_trails`).
    trail: Option<Entity>,
    rng: Rng,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            enabled: false,
            weapon: WeaponKind::Sword,
            power: 1.0,
            carve: 1.0,
            extent: 1.0,
            hand_offset: Vec2::ZERO,
            elbow_angle: 0.0,
            history: VecDeque::new(),
            time: 0.0,
            script: None,
            swing: SwingPhase::Idle,
            locked_sword: None,
            forearm_prev: Vec3::NEG_Z,
            return_rot: Quat::IDENTITY,
            return_blend: 0.0,
            parry_timer: 0.0,
            bounce_start: Vec2::ZERO,
            bounce_end: Vec2::ZERO,
            stab: StabPhase::Idle,
            spear_z: 0.0,
            thrust_timer: 0.0,
            thrust_start_offset: Vec2::ZERO,
            thrust_start_z: 0.0,
            recovery_start_z: 0.0,
            bow: BowPhase::Idle,
            charge: 0.0,
            bow_cooldown: 0.0,
            hit: Vec::new(),
            struck_terrain: false,
            prev_tip: None,
            prev_reach: None,
            swing_velocity: Vec3::ZERO,
            spent: false,
            swept: None,
            prev_swept: None,
            force: 1.0,
            prev_force: 1.0,
            dot_scale: DOT_SCALE,
            stroke: Stroke::default(),
            turned: 0.0,
            prev_aim: None,
            in_flight: Vec::new(),
            gusts: Vec::new(),
            lmb_prev: false,
            fists: [Fist::default(); 2],
            grade: Grade::Steel,
            trail: None,
            rng: Rng(0x9e37_79b9),
        }
    }
}

impl Combat {
    /// Switch weapons (resets every weapon's state).
    pub fn equip(&mut self, weapon: WeaponKind) {
        *self = Self { enabled: self.enabled, weapon, grade: self.grade, elbow_angle: self.elbow_angle, script: self.script, ..default() };
    }

    /// Is the weapon in use (gripped / charging / drawing)? The camera slows.
    /// How far a slash reaches (m): the blade, projected further by INT
    /// (`extent`).
    /// (Fists: a punch's reach from the eye.)
    pub fn reach(&self) -> f32 {
        let base = if self.weapon == WeaponKind::Fists { FIST_REACH } else { SWORD_LENGTH };
        base * self.extent
    }

    /// How far past `reach` a slash's force carries on, weakening to nothing
    /// (a punch's, a shorter way).
    pub fn fade(&self) -> f32 {
        if self.weapon == WeaponKind::Fists { 0.2 + 0.3 * self.reach() } else { 0.5 + 0.5 * self.reach() }
    }

    /// The furthest a slash does anything.
    pub fn range(&self) -> f32 {
        self.reach() + self.fade()
    }

    /// A slash's strength `d` m out from the hand: 1 out to `reach`,
    /// falling to 0 at `range`.
    pub fn strength_at(&self, d: f32) -> f32 {
        falloff(d, self.reach(), self.fade())
    }

    /// A punch's (reach, fade): a jab carries a little further than a hook,
    /// and stored strength carries either a little further still.
    fn punch_reach(&self, kind: PunchKind, wind: f32) -> (f32, f32) {
        let k = if kind == PunchKind::Jab { JAB_REACH } else { HOOK_REACH };
        let reach = FIST_REACH * k * (1.0 + FIST_CHARGE_REACH * wind) * self.extent;
        (reach, 0.2 + 0.3 * reach)
    }

    /// What fist `i` would throw if let go now: a jab with the dot inside
    /// the ring; outside it, a backhand when the dot is out on the fist's
    /// own side, otherwise a hook (across the body, or up / down).
    pub fn punch_kind(&self, i: usize) -> PunchKind {
        let side = if i == 0 { -1.0 } else { 1.0 };
        let len = self.hand_offset.length();
        if len < HAND_MAX_RADIUS {
            PunchKind::Jab
        } else if self.hand_offset.x * side > 0.5 * len {
            PunchKind::Backhand
        } else {
            PunchKind::Hook
        }
    }

    /// A fist is charging with the dot out of the ring: let go for a hook.
    pub fn fist_hook_ready(&self) -> bool {
        self.fist_charging() && self.hand_offset.length() >= HAND_MAX_RADIUS
    }

    /// The sword's blade as a line in the world: (hand, direction).
    fn blade_line(&self, view: &GlobalTransform) -> (Vec3, Vec3) {
        let (_, _, hand) = arm_positions(self.elbow_angle, self.hand_offset);
        let blade = self.locked_sword.unwrap_or_else(|| idle_sword_dir(self.hand_offset));
        (view.transform_point(hand), view.rotation() * blade)
    }

    /// The aim ray: from the eye through the hand dot on screen (eye, direction).
    pub fn aim_ray(&self, view: &GlobalTransform) -> (Vec3, Vec3) {
        let o = self.hand_offset * self.dot_scale;
        (view.translation(), view.rotation() * Vec3::new(o.x, o.y, -1.0).normalize())
    }

    /// How fast the gripped blade is swinging (m/s).
    pub fn swing_speed(&self) -> f32 {
        self.swing_velocity.length()
    }

    /// How much of its strength a gripped slash has from its speed (0..1).
    pub fn pace(&self) -> f32 {
        if self.spent {
            return 0.0;
        }
        ((self.swing_speed() - SLASH_MIN_SPEED) / (SLASH_FULL_SPEED - SLASH_MIN_SPEED)).clamp(0.0, 1.0)
    }

    /// The groove's full half-width (STR).
    fn groove_half_width(&self) -> f32 {
        GROOVE_HALF_WIDTH * self.carve.max(1.0)
    }

    /// Send something out with the slash's force: it lands once the force
    /// has flown from the steel's tip to `d` m out.
    fn launch(&mut self, d: f32, landing: Landing) {
        self.launch_after(0.0, d, landing);
    }

    /// `launch`, setting out `delay` s from now (a hook partway round).
    fn launch_after(&mut self, delay: f32, d: f32, landing: Landing) {
        let steel = if self.weapon == WeaponKind::Fists { FIST_EXTEND } else { SWORD_LENGTH };
        self.in_flight.push((delay + (d - steel).max(0.0) / WAVE_SPEED, landing));
    }

    /// Plough the groove on from its last point to `to`.
    fn plough(&mut self, to: Furrow) {
        let Some(from) = self.stroke.last else {
            self.stroke.last = Some(to);
            return;
        };
        let groove = Groove {
            a: from.at,
            b: to.at,
            normal: (from.normal + to.normal).normalize_or(to.normal),
            into: (from.into + to.into).normalize_or(to.into),
            half_width: [from.half_width, to.half_width],
            depth: [from.depth, to.depth],
        };
        let step = from.at.distance(to.at);
        self.stroke.pending = None;
        if step > 1e-4 {
            self.stroke.along = (to.at - from.at) / step;
        }
        self.stroke.last = Some(to);
        self.launch(from.d.max(to.d), Landing::Cut(Shape::Groove(groove)));
    }

    /// End the groove: it runs on a little past where the slash left it
    /// (hugging the surface), tapering to a point.
    fn finish_stroke(&mut self, terrain: &Terrain) {
        // Cut on to wherever it got to (a narrow trunk can be crossed
        // between stretches).
        if let Some(p) = self.stroke.pending {
            self.plough(p);
        }
        let (Some(last), along) = (self.stroke.last, self.stroke.along) else { return };
        if along == Vec3::ZERO {
            self.stroke = Stroke::default();
            return;
        }
        let tail = GROOVE_TAIL * last.half_width;
        const STEPS: usize = 4;
        for i in 1..=STEPS {
            let f = i as f32 / STEPS as f32;
            let flat = last.at + along * tail * f;
            // Down onto the surface if it's near (a slope, a bump).
            let lift = last.half_width * 2.0;
            let at = terrain.raycast(flat + last.normal * lift, -last.normal, lift * 2.0).map_or(flat, |h| h.point);
            let taper = 1.0 - f;
            self.plough(Furrow { at, normal: last.normal, into: last.into, half_width: (last.half_width * taper).max(0.01), depth: last.depth * taper, d: last.d + tail * f });
        }
        self.stroke = Stroke::default();
    }

    pub fn engaged(&self) -> bool {
        match self.weapon {
            WeaponKind::Sword => self.swing == SwingPhase::Active,
            WeaponKind::Spear => self.stab != StabPhase::Idle,
            WeaponKind::Bow => self.bow == BowPhase::Drawing,
            WeaponKind::Fists => self.fists.iter().any(|f| f.phase != StabPhase::Idle),
        }
    }

    /// Is either fist winding up?
    pub fn fist_charging(&self) -> bool {
        self.fists.iter().any(|f| f.phase == StabPhase::Charging)
    }

    /// A gripped swing would technique-crit right now: a full-length swing
    /// whose recent trail crosses the inner circle.
    pub fn technique_ready(&self) -> bool {
        self.weapon == WeaponKind::Sword && self.swing == SwingPhase::Active && technique(&self.history, self.time)
    }

    /// The hand's current radius limit for the equipped weapon and phase.
    fn max_radius(&self) -> f32 {
        match self.weapon {
            WeaponKind::Sword => {
                if self.swing == SwingPhase::Active {
                    HAND_MAX_RADIUS_GRIPPED
                } else {
                    // Contract smoothly after a release instead of snapping.
                    HAND_MAX_RADIUS + (HAND_MAX_RADIUS_GRIPPED - HAND_MAX_RADIUS) * self.return_blend
                }
            }
            WeaponKind::Spear => {
                if self.stab == StabPhase::Charging { SPEAR_CHARGE_RADIUS } else { SPEAR_IDLE_RADIUS }
            }
            WeaponKind::Bow => {
                if self.bow == BowPhase::Drawing { BOW_CHARGE_RADIUS } else { BOW_IDLE_RADIUS }
            }
            WeaponKind::Fists => {
                if self.fist_charging() { SPEAR_CHARGE_RADIUS } else { SPEAR_IDLE_RADIUS }
            }
        }
    }

    fn roll_crit(&mut self) -> bool {
        self.rng.f() < CRIT_CHANCE
    }
}

/// Strength `d` m out: 1 out to `reach`, falling to 0 over `fade`.
fn falloff(d: f32, reach: f32, fade: f32) -> f32 {
    (1.0 - (d - reach).max(0.0) / fade).clamp(0.0, 1.0)
}

/// Bow draw (0..1) for a hand dragged out to `hand_offset`.
fn bow_charge(hand_offset: Vec2) -> f32 {
    ((hand_offset.length() - BOW_IDLE_RADIUS) / (BOW_CHARGE_RADIUS - BOW_IDLE_RADIUS)).clamp(0.0, 1.0)
}

/// Technique crit test over the hand history (see `Combat::technique_ready`).
fn technique(history: &VecDeque<(f32, Vec2)>, now: f32) -> bool {
    let crossed = history_min_dist(history, now, TECHNIQUE_HIT_WINDOW) < HAND_MAX_RADIUS;
    let reach = history.iter().map(|(_, o)| o.length()).fold(0.0, f32::max);
    crossed && reach >= TECHNIQUE_SWING_THRESHOLD
}

/// Closest approach to the center of the hand trail's last `window` seconds.
fn history_min_dist(history: &VecDeque<(f32, Vec2)>, now: f32, window: f32) -> f32 {
    let cutoff = now - window;
    let mut best = f32::MAX;
    let mut prev: Option<Vec2> = None;
    for &(t, p) in history {
        if let Some(a) = prev
            && t >= cutoff {
                let seg = p - a;
                let u = if seg.length_squared() > 0.0 { (-a.dot(seg) / seg.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                best = best.min((a + seg * u).length()).min(p.length());
            }
        prev = Some(p);
    }
    best
}

/// Recent hand velocity (m/s, camera space) from the history.
fn hand_velocity(history: &VecDeque<(f32, Vec2)>, now: f32) -> Vec2 {
    let first = history.iter().find(|(t, _)| *t >= now - 0.06);
    match (first, history.back()) {
        (Some(&(t0, o0)), Some(&(t1, o1))) if t1 - t0 > 0.001 => (o1 - o0) / (t1 - t0),
        _ => Vec2::ZERO,
    }
}

// ── Arm model (camera space: +x right, +y up, -z forward) ──────────────────

/// Where the hand rests (dot at center), camera space: low and to the right
/// of the eye, chest height on a body, so an armed human's arm is relaxed
/// and bent while first person still shows the hand at the screen's edge.
pub const HAND_BASE: Vec3 = Vec3::new(0.16, -0.16, -0.46);

/// (shoulder, elbow, hand) in camera space.
pub fn arm_positions(elbow_angle: f32, hand_offset: Vec2) -> (Vec3, Vec3, Vec3) {
    let shoulder = Vec3::new(0.38, -0.22, -0.06);
    // The elbow sits straight behind the resting hand, so the
    // forearm points forward: moving the hand any direction swings the
    // gripped blade cleanly along that line (an elbow off to the side would
    // roll the blade and bend vertical and diagonal cuts sideways).
    // As the hand moves away from center it also comes in toward the body
    // (a raised or wound-up sword is held closer, elbow bent); the elbow
    // comes in with it, so the forearm, and with it how the blade turns,
    // is unchanged.
    let pull = hand_pull(hand_offset);
    let elbow = HAND_BASE + Vec3::new(elbow_angle.sin() * 0.12, (elbow_angle.cos() - 1.0) * 0.04, 0.17 + pull);
    let hand = HAND_BASE + hand_offset.extend(pull);
    (shoulder, elbow, hand)
}

/// How far (m) the hand comes in toward the body for a given offset: none
/// at center, `HAND_PULL` once the dot is out at a strike's starting radius.
pub const HAND_PULL: f32 = 0.12;

pub fn hand_pull(hand_offset: Vec2) -> f32 {
    let u = (hand_offset.length() / HAND_MAX_RADIUS).clamp(0.0, 1.0);
    HAND_PULL * u * u * (3.0 - 2.0 * u)
}

/// Idle blade direction (camera space): toward the dot, 0→90° off straight
/// ahead as the dot goes 0→`HAND_MAX_RADIUS`.
pub fn idle_sword_dir(hand_offset: Vec2) -> Vec3 {
    let len = hand_offset.length();
    if len <= 0.001 {
        return Vec3::NEG_Z;
    }
    let a = (len / HAND_MAX_RADIUS).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    let uv = hand_offset / len;
    Vec3::new(uv.x * a.sin(), uv.y * a.sin(), -a.cos()).normalize_or(Vec3::NEG_Z)
}

/// Spear direction (camera space) that puts the tip on the crosshair line
/// despite the hand sitting off to the right and below.
pub fn spear_tip_dir(hand_offset: Vec2) -> Vec3 {
    tip_dir(hand_offset, SPEAR_LENGTH)
}

/// Direction (camera space) that puts the tip of a `length` weapon on the
/// crosshair line from wherever the hand is.
pub fn tip_dir(hand_offset: Vec2, length: f32) -> Vec3 {
    let bx = HAND_BASE.x + hand_offset.x;
    let by = -HAND_BASE.y - hand_offset.y;
    let fwd = (length * length - bx * bx - by * by).max(0.0).sqrt();
    Vec3::new(-bx, by, -fwd) / length
}

/// Where the hand is and how the held weapon is oriented, in view space
/// (+x right, +y up, -z forward from the eye; the weapon mesh runs along +Y).
/// The first-person viewmodel and armed humans' bodies both use this, so a
/// swing looks the same from inside and outside.
pub fn weapon_pose(c: &Combat) -> (Vec3, Quat) {
    let (_, _, hand) = arm_positions(c.elbow_angle, c.hand_offset);
    match c.weapon {
        WeaponKind::Sword => {
            let idle = Quat::from_rotation_arc(Vec3::Y, idle_sword_dir(c.hand_offset));
            let rot = match c.locked_sword {
                Some(blade) => Quat::from_rotation_arc(Vec3::Y, blade),
                None if c.return_blend > 0.0 => c.return_rot.slerp(idle, 1.0 - c.return_blend),
                None => idle,
            };
            (hand, rot)
        }
        WeaponKind::Spear => (hand + Vec3::NEG_Z * c.spear_z, Quat::from_rotation_arc(Vec3::Y, spear_tip_dir(c.hand_offset))),
        WeaponKind::Bow => (hand, Quat::IDENTITY),
        WeaponKind::Fists => (fist_pose(c, 1), Quat::IDENTITY),
    }
}

/// Where fist `i` (0 left, 1 right) is, in view space: up in a guard by
/// the chin, drawn back and down as it winds, driven out toward the
/// crosshair line as it punches.
/// A hook or backhand swings out to where its sweep starts, then round in
/// an arc across the front toward the dot (so a backhand first crosses the
/// body), and comes straight back to the guard.
pub fn fist_pose(c: &Combat, i: usize) -> Vec3 {
    let f = &c.fists[i];
    let side = if i == 0 { -1.0 } else { 1.0 };
    let guard = Vec3::new(0.19 * side, -0.22, -0.36);
    if f.out < 0.0 {
        // Wound back: drawn in by how much is stored, and leaning away from
        // the dot (toward where a hook's sweep would start). Both follow
        // the dot smoothly, whichever punch it picks.
        let wound = -f.out;
        let l = f.lean;
        let u = ((l.length() - 0.4) / 0.9).clamp(0.0, 1.0);
        let back = Vec3::new(0.04 * side, -0.03, 0.1).lerp(Vec3::new(0.0, -0.02, 0.08), u * u * (3.0 - 2.0 * u));
        let shift = -l.extend(0.0) * 0.07 * (wound * 3.0).min(1.0) * (0.4 + 0.6 * wound);
        return guard + back * wound + shift;
    }
    if f.kind == PunchKind::Jab {
        let strike = Vec3::new(0.04 * side, -0.08, -FIST_EXTEND);
        return guard.lerp(strike, f.out);
    }
    let sweep = f.sweep.extend(0.0);
    let arc = |s: f32| {
        let a = (2.0 * s - 1.0) * HOOK_ARC;
        Vec3::new(0.0, -0.12, -0.05) + (Vec3::NEG_Z * a.cos() + sweep * a.sin()) * 0.5
    };
    if f.phase == StabPhase::Recovery {
        return guard.lerp(arc(1.0), f.out);
    }
    if f.out < HOOK_WIND_OUT {
        let u = f.out / HOOK_WIND_OUT;
        return guard.lerp(arc(0.0), u * u * (3.0 - 2.0 * u));
    }
    arc(hook_progress(f.out))
}

/// A hook spends the first this-much of its `out` getting to the start of
/// its sweep.
const HOOK_WIND_OUT: f32 = 0.3;

/// How far round its sweep (0..1) a hook is at `out`.
fn hook_progress(out: f32) -> f32 {
    ((out - HOOK_WIND_OUT) / (1.0 - HOOK_WIND_OUT)).clamp(0.0, 1.0)
}

/// A hook's force, `s` of the way round its sweep (camera space): across
/// the crosshair from the far side toward the dot.
fn hook_dir(sweep: Vec2, s: f32) -> Vec3 {
    let a = (2.0 * s - 1.0) * HOOK_SPREAD;
    Vec3::NEG_Z * a.cos() + sweep.extend(0.0) * a.sin()
}

/// A strike landed on `target`.
#[derive(Message, Clone, Copy, Debug)]
pub struct CombatHit {
    pub target: Entity,
    /// Which way the weapon was moving (world).
    pub dir: Vec3,
    pub point: Vec3,
    /// Where the attacker stood.
    pub from: Vec3,
    pub damage: f32,
    pub crit: bool,
    pub technique: bool,
    /// Who struck it (the player, an armed human), if anyone in particular.
    pub by: Option<Entity>,
}

impl CombatHit {
    /// Horizontal knockback direction: away from the attacker, plus the
    /// sideways part of the weapon's motion (an overhead chop, whose blade
    /// moves back toward the attacker, never pulls the target in).
    pub fn push_dir(&self) -> Vec3 {
        let away = (self.point - self.from).with_y(0.0).normalize_or_zero();
        let motion = self.dir.with_y(0.0);
        let sideways = motion - away * motion.dot(away);
        (away + sideways).normalize_or(away)
    }
}

/// Something a weapon can hit: an upright capsule from its feet.
#[derive(Component, Clone, Copy, Debug)]
pub struct Hittable {
    pub radius: f32,
    pub height: f32,
}

impl Hittable {
    /// Torso center (what sword and arrow checks aim at).
    pub fn center(&self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * (self.height * 0.43)
    }
}

/// A flying (or stuck) player arrow.
#[derive(Component)]
pub struct Arrow {
    vel: Vec3,
    damage: f32,
    /// Loosed at full draw (a technique hit).
    full: bool,
    life: f32,
    hit: Vec<Entity>,
    stuck: bool,
}

/// First-person viewmodel parts (children of the camera).
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum ViewPart {
    Sword,
    Spear,
    Bow,
    /// Weapon arm, elbow → hand.
    Forearm,
    /// Bow string arm (draw hand).
    DrawArm,
    StringUpper,
    StringLower,
    /// Arrow resting on the string while drawing.
    NockedArrow,
}

#[derive(Resource)]
struct ViewAssets {
    arrow: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    /// Sword and spear, steel and wooden.
    swords: [Handle<Mesh>; 2],
    spears: [Handle<Mesh>; 2],
}

pub struct CombatPlugin;

/// The player's weapon systems (input → `Combat` → viewmodel).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CombatSet;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Combat>()
            .add_message::<CombatHit>()
            .add_systems(Update, (attach_viewmodel, update_combat, aim_marker, pose_viewmodel, fly_arrows).chain().in_set(CombatSet).after(TerrainSet))
            // After every wielder has stepped (armed humans, in Update).
            .add_systems(Startup, trail_assets)
            .add_systems(PostUpdate, ((slash_trails, draw_trails).chain(), send_gusts));
    }
}

// ── Meshes ─────────────────────────────────────────────────────────────────

pub fn sword_mesh() -> Mesh {
    // Along +Y from the hand.
    let mut b = MeshBuilder::new();
    let leather = Color::srgb(0.32, 0.20, 0.12);
    let iron = Color::srgb(0.42, 0.42, 0.45);
    let steel = Color::srgb(0.80, 0.82, 0.86);
    b.prism(Vec3::Y * -0.07, Vec3::Y * 0.06, 0.016, 0.016, 6, 1.0, leather);
    b.blob(Vec3::Y * -0.085, Vec3::splat(0.022), 0.05, 5, iron, |_| true);
    b.cuboid(Vec3::Y * 0.07, Vec3::new(0.07, 0.011, 0.018), iron);
    b.prism(Vec3::Y * 0.08, Vec3::Y * SWORD_LENGTH, 0.022, 0.003, 4, 0.22, steel);
    b.build()
}

pub fn spear_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let wood = Color::srgb(0.55, 0.40, 0.24);
    let iron = Color::srgb(0.62, 0.63, 0.66);
    b.prism(Vec3::Y * -0.12, Vec3::Y * (SPEAR_LENGTH - 0.18), 0.017, 0.015, 6, 1.0, wood);
    b.prism(Vec3::Y * (SPEAR_LENGTH - 0.2), Vec3::Y * SPEAR_LENGTH, 0.03, 0.002, 4, 0.35, iron);
    b.build()
}

/// A crooked branch held as a sword: thick at the grip, tapering to a
/// splintered tip, with a knot and a broken-off twig.
pub fn branch_sword_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let bark = Color::srgb(0.36, 0.25, 0.16);
    let pale = Color::srgb(0.66, 0.54, 0.36);
    let bends = [Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.0, 0.18, 0.004), Vec3::new(0.012, 0.42, -0.006), Vec3::new(-0.006, 0.66, 0.008), Vec3::new(0.008, SWORD_LENGTH, 0.0)];
    let radii = [0.026, 0.024, 0.02, 0.016, 0.006];
    for k in 0..4 {
        b.prism(bends[k], bends[k + 1], radii[k], radii[k + 1], 5, 1.0, if k == 3 { pale } else { bark });
    }
    b.blob(bends[2], Vec3::splat(0.026), 0.3, 11, bark, |_| true);
    b.prism(bends[1] + Vec3::Y * 0.1, bends[1] + Vec3::new(0.06, 0.17, 0.0), 0.009, 0.004, 4, 1.0, bark);
    b.build()
}

/// A long straight branch with its end whittled to a pale point.
pub fn branch_spear_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    let bark = Color::srgb(0.38, 0.27, 0.17);
    let pale = Color::srgb(0.70, 0.58, 0.40);
    let tip = SPEAR_LENGTH;
    let bends = [Vec3::new(0.0, -0.12, 0.0), Vec3::new(0.006, tip * 0.35, -0.004), Vec3::new(-0.005, tip * 0.7, 0.005), Vec3::new(0.0, tip - 0.22, 0.0)];
    for k in 0..3 {
        b.prism(bends[k], bends[k + 1], 0.019 - 0.002 * k as f32, 0.017 - 0.002 * k as f32, 5, 1.0, bark);
    }
    b.prism(bends[3], Vec3::Y * tip, 0.014, 0.001, 5, 1.0, pale);
    // A stub where a side branch was snapped off.
    b.prism(bends[1], bends[1] + Vec3::new(-0.05, 0.06, 0.0), 0.008, 0.005, 4, 1.0, bark);
    b.build()
}

pub fn bow_mesh() -> Mesh {
    // Grip at the origin, limbs curving up (+Y) and down, bellying forward (-Z).
    let mut b = MeshBuilder::new();
    let wood = Color::srgb(0.48, 0.30, 0.16);
    let grip = Color::srgb(0.25, 0.16, 0.10);
    let limb = |t: f32| Vec3::new(0.0, t * 0.40, -0.08 * (1.0 - t * t));
    for sign in [-1.0f32, 1.0] {
        for k in 0..4 {
            let (t0, t1) = (k as f32 / 4.0, (k + 1) as f32 / 4.0);
            let (a, c) = (limb(t0), limb(t1));
            b.prism(a * Vec3::new(1.0, sign, 1.0), c * Vec3::new(1.0, sign, 1.0), 0.02 - 0.003 * k as f32, 0.017 - 0.003 * k as f32, 5, 0.6, wood);
        }
    }
    b.prism(Vec3::Y * -0.07, Vec3::Y * 0.07, 0.024, 0.024, 6, 1.0, grip);
    b.build()
}

/// Bow limb tips (bow-local).
const BOW_TIP: Vec3 = Vec3::new(0.0, 0.40, 0.0);

fn arrow_mesh() -> Mesh {
    let mut b = MeshBuilder::new();
    b.prism(Vec3::ZERO, Vec3::Y * 0.7, 0.008, 0.008, 4, 1.0, Color::srgb(0.65, 0.52, 0.34));
    b.prism(Vec3::Y * 0.68, Vec3::Y * 0.78, 0.018, 0.001, 4, 0.4, Color::srgb(0.5, 0.5, 0.52));
    b.cuboid(Vec3::Y * 0.05, Vec3::new(0.025, 0.05, 0.002), Color::srgb(0.85, 0.85, 0.80));
    b.build()
}

/// A unit segment along +Y (scaled to span two points).
fn segment_mesh(radius: f32, color: Color) -> Mesh {
    let mut b = MeshBuilder::new();
    b.prism(Vec3::ZERO, Vec3::Y, radius, radius * 0.85, 6, 1.0, color);
    b.build()
}

fn attach_viewmodel(
    mut commands: Commands,
    cams: Query<Entity, Added<FirstPersonCamera>>,
    assets: Res<HumanAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for cam in &cams {
        let sleeve = Color::srgb(0.34, 0.30, 0.42);
        let parts = [
            (ViewPart::Sword, sword_mesh()),
            (ViewPart::Spear, spear_mesh()),
            (ViewPart::Bow, bow_mesh()),
            (ViewPart::Forearm, segment_mesh(0.028, sleeve)),
            (ViewPart::DrawArm, segment_mesh(0.028, sleeve)),
            (ViewPart::StringUpper, segment_mesh(0.003, Color::srgb(0.9, 0.88, 0.8))),
            (ViewPart::StringLower, segment_mesh(0.003, Color::srgb(0.9, 0.88, 0.8))),
            (ViewPart::NockedArrow, arrow_mesh()),
        ];
        for (part, mesh) in parts {
            let e = commands
                .spawn((part, Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.material.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster))
                .id();
            commands.entity(cam).add_child(e);
        }
        commands.insert_resource(ViewAssets {
            arrow: meshes.add(arrow_mesh()),
            material: assets.material.clone(),
            swords: [assets.sword.clone(), assets.branch_sword.clone()],
            spears: [assets.spear.clone(), assets.branch_spear.clone()],
        });
    }
}

fn cursor_locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

// ── The weapon state machines ──────────────────────────────────────────────

/// Snapshot every `Hittable` (except the player) for this frame's strikes.
pub fn snapshot_targets<F: bevy::ecs::query::QueryFilter>(targets: &Query<(Entity, &GlobalTransform, &Hittable), F>) -> Vec<Target> {
    targets.iter().map(|(entity, tf, h)| Target { entity, feet: tf.translation(), hittable: *h }).collect()
}

/// The player's weapon: gather mouse / LMB / strafe (or the scripted
/// override) and step the shared state machine from the camera.
#[allow(clippy::too_many_arguments)]
fn update_combat(
    mut commands: Commands,
    time: Res<Time>,
    motion: Res<AccumulatedMouseMotion>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursors: Query<&CursorOptions>,
    mut combat: ResMut<Combat>,
    mut terrain: ResMut<Terrain>,
    mut players: Query<(Entity, &mut FirstPerson, &Transform)>,
    // (Not the Core's own mobs: they're on your side.)
    // (Not the Core's own mobs, nor the Core: they're on your side.)
    targets: Query<(Entity, &GlobalTransform, &Hittable), (Without<FirstPerson>, Without<crate::dungeon::Mob>, Without<crate::dungeon::Core>)>,
    view: Option<Res<ViewAssets>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let _t = crate::profile::scope("combat: update_combat");
    let Ok((me, fp, feet)) = players.single() else { return };
    let idle = fp.idle;
    // Wield from the eye (the first-person camera; in third person the
    // camera is elsewhere but the weapon is still held from the eye).
    let cam = &fp.eye(feet);
    let dt = time.delta_secs().min(0.05);
    let c = &mut *combat;
    if let Ok((_, mut fp, _)) = players.single_mut() {
        fp.look_scale = if c.enabled && c.engaged() { ENGAGED_LOOK_SCALE } else { 1.0 };
    }
    if !c.enabled {
        c.lmb_prev = false;
        return;
    }
    // (Not while the player's attention is elsewhere: the overseer view.)
    let live = cursor_locked(&cursors) && !idle;
    let (mouse_px, lmb, rmb) = match c.script {
        Some(s) => (s.mouse, s.lmb, s.rmb),
        None if live => (motion.delta, mouse.pressed(MouseButton::Left), mouse.pressed(MouseButton::Right)),
        None => (Vec2::ZERO, false, false),
    };
    let strafe = keys.pressed(KeyCode::KeyD) as i32 as f32 - keys.pressed(KeyCode::KeyA) as i32 as f32;
    let snapshot = snapshot_targets(&targets);
    let (mut out_hits, mut arrows) = (Vec::new(), Vec::new());
    let mut world = Strikes { terrain: &mut terrain, targets: &snapshot, owner: Some(me), hits: &mut out_hits, arrows: &mut arrows };
    c.step(WieldInput { mouse: mouse_px, lmb, rmb, strafe }, dt, cam, &mut world);
    hits.write_batch(out_hits);
    if let Some(view) = &view {
        for (at, vel, damage, full) in arrows {
            spawn_arrow(&mut commands, view, at, vel, damage, full);
        }
    }
}

fn spawn_arrow(commands: &mut Commands, view: &ViewAssets, at: Vec3, vel: Vec3, damage: f32, full: bool) {
    commands.spawn((
        Arrow { vel, damage, full, life: ARROW_LIFETIME, hit: Vec::new(), stuck: false },
        Mesh3d(view.arrow.clone()),
        MeshMaterial3d(view.material.clone()),
        Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, vel.normalize_or(Vec3::NEG_Z))),
    ));
}

impl Combat {
    /// Advance this wielder's weapon by `dt` with this frame's `input`.
    /// `view` is the eye: the camera for the player, the head's eye frame
    /// for a human. Hits, terrain marks and arrows go through `world`.
    pub fn step(&mut self, input: WieldInput, dt: f32, view: &GlobalTransform, world: &mut Strikes) {
        // What this step breaks off is the owner's (see `inventory`), and
        // a weapon bites into rock that bare fists barely mark.
        world.terrain.sculptor = world.owner;
        world.terrain.bite = if matches!(self.weapon, WeaponKind::Fists) { 0.0 } else { self.grade.bite() };
        self.wield(input, dt, view, world);
        world.terrain.sculptor = None;
        world.terrain.bite = 0.0;
    }

    fn wield(&mut self, input: WieldInput, dt: f32, view: &GlobalTransform, world: &mut Strikes) {
        self.prev_swept = self.swept.take();
        self.prev_force = std::mem::replace(&mut self.force, 1.0);
        let c = self;
        c.time += dt;
        let (mouse_px, lmb_held) = (input.mouse, input.lmb);
        let lmb_pressed = lmb_held && !c.lmb_prev;
        c.lmb_prev = lmb_held;

        // Elbow drifts with strafing.
        c.elbow_angle = (c.elbow_angle + input.strafe.clamp(-1.0, 1.0) * ELBOW_DRIFT_SPEED * dt).clamp(-ELBOW_MAX_ANGLE, ELBOW_MAX_ANGLE);

        // Hand follows the mouse in sub-steps, sprung back past its radius.
        let thrusting = c.stab == StabPhase::Thrusting;
        if c.swing != SwingPhase::ParryRecovery && !thrusting {
            let step = Vec2::new(mouse_px.x, -mouse_px.y) * HAND_SENSITIVITY / PRECISION_SUBS as f32;
            let max_r = c.max_radius();
            let decay = (1.0 - HAND_SPRING * dt / PRECISION_SUBS as f32).max(0.0);
            for _ in 0..PRECISION_SUBS {
                c.hand_offset += step;
                let len = c.hand_offset.length();
                if len > max_r {
                    c.hand_offset *= (max_r + (len - max_r) * decay) / len;
                }
            }
        }

        // Knocked-back blade: animate the bounce, ignore input.
        if c.swing == SwingPhase::ParryRecovery {
            c.parry_timer -= dt;
            let t = (1.0 - c.parry_timer / PARRY_BOUNCE_DURATION).clamp(0.0, 1.0);
            let t = 1.0 - (1.0 - t) * (1.0 - t);
            c.hand_offset = c.bounce_start.lerp(c.bounce_end, t);
            if c.parry_timer <= 0.0 {
                c.hand_offset = c.bounce_end;
                c.swing = SwingPhase::Idle;
                // Keep the radius wide enough that the hand doesn't spring.
                let needed = ((c.bounce_end.length() - HAND_MAX_RADIUS) / (HAND_MAX_RADIUS_GRIPPED - HAND_MAX_RADIUS)).clamp(0.0, 1.0);
                c.return_blend = c.return_blend.max(needed);
            }
        }

        let now = c.time;
        let offset = c.hand_offset;
        c.history.push_back((now, offset));
        while c.history.front().is_some_and(|(t, _)| now - t > TECHNIQUE_WINDOW) {
            c.history.pop_front();
        }

        match c.weapon {
            WeaponKind::Sword => {
                if lmb_pressed && c.swing == SwingPhase::Idle {
                    let (_, elbow, hand) = arm_positions(c.elbow_angle, c.hand_offset);
                    c.locked_sword = Some(idle_sword_dir(c.hand_offset));
                    c.forearm_prev = (hand - elbow).normalize_or(Vec3::NEG_Z);
                    c.swing = SwingPhase::Active;
                    c.history.clear();
                    c.hit.clear();
                    c.struck_terrain = false;
                    c.stroke = Stroke::default();
                    c.turned = 0.0;
                    c.prev_aim = None;
                    c.prev_tip = None;
                    c.prev_reach = None;
                    c.swing_velocity = Vec3::ZERO;
                    c.spent = false;
                    c.trail = None;
                }
                if !lmb_held && c.swing == SwingPhase::Active {
                    c.finish_stroke(world.terrain);
                    if let Some(blade) = c.locked_sword {
                        c.return_rot = Quat::from_rotation_arc(Vec3::Y, blade);
                        c.return_blend = 1.0;
                    }
                    c.locked_sword = None;
                    c.swing = SwingPhase::Idle;
                }
                // Parallel transport: the blade stays rigid in the hand as the forearm turns.
                if c.swing == SwingPhase::Active {
                    let (_, elbow, hand) = arm_positions(c.elbow_angle, c.hand_offset);
                    let forearm = (hand - elbow).normalize_or(Vec3::NEG_Z);
                    if let Some(blade) = c.locked_sword.as_mut() {
                        *blade = (Quat::from_rotation_arc(c.forearm_prev, forearm) * *blade).normalize_or(forearm);
                    }
                    c.forearm_prev = forearm;
                    sword_strike(c, dt, world, view);
                }
                c.return_blend = (c.return_blend - dt / SWORD_RETURN_TIME).max(0.0);
            }
            WeaponKind::Spear => stab_step(c, lmb_held, lmb_pressed, dt, world, view),
            WeaponKind::Fists => fists_step(c, [input.lmb, input.rmb], dt, world, view),
            WeaponKind::Bow => match c.bow {
                BowPhase::Idle => {
                    if lmb_pressed {
                        c.bow = BowPhase::Drawing;
                        c.charge = 0.0;
                    }
                }
                BowPhase::Drawing => {
                    // The string tugs the hand back; the draw is how far out it is.
                    c.hand_offset *= (-BOW_TENSION * dt).exp();
                    c.charge = bow_charge(c.hand_offset);
                    if !lmb_held {
                        if c.charge >= BOW_MIN_CHARGE {
                            // (INT: faster, so further.)
                            let speed = (ARROW_SPEED_MIN + (ARROW_SPEED_MAX - ARROW_SPEED_MIN) * c.charge) * c.extent;
                            let (_, _, hand) = arm_positions(c.elbow_angle, c.hand_offset);
                            // A hand still moving at release throws the shot off along that motion.
                            let wobble = (hand_velocity(&c.history, c.time) * BOW_WOBBLE).clamp_length_max(BOW_MAX_WOBBLE);
                            let fwd = view.rotation() * Vec3::new(wobble.x, wobble.y, -1.0).normalize();
                            let at = view.transform_point(hand) + fwd * 0.30;
                            world.arrows.push((at, fwd * speed, BASE_ATTACK * c.charge * c.power, c.charge >= 0.8));
                        }
                        c.bow = BowPhase::Cooldown;
                        c.bow_cooldown = BOW_COOLDOWN;
                        c.charge = 0.0;
                        // The string snaps the hand back to rest.
                        c.hand_offset = Vec2::ZERO;
                    }
                }
                BowPhase::Cooldown => {
                    c.bow_cooldown -= dt;
                    if c.bow_cooldown <= 0.0 {
                        // Still holding LMB: draw again right away.
                        if lmb_held {
                            c.bow = BowPhase::Drawing;
                            c.charge = 0.0;
                        } else {
                            c.bow = BowPhase::Idle;
                        }
                    }
                }
            },
        }

        // The slash's force lands wherever it has flown to by now. Only a
        // couple of cuts a frame (a groove's tail arrives all at once); the
        // rest land next frame.
        let mut cuts = 0;
        c.in_flight.retain_mut(|(t, landing)| {
            *t -= dt;
            if *t > 0.0 {
                return true;
            }
            match *landing {
                Landing::Hit(hit) => world.hits.push(hit),
                Landing::Puff(at, dir, size) => c.gusts.push(puff(at, dir, size)),
                Landing::Cut(_) if cuts >= CUTS_PER_FRAME => return true,
                Landing::Cut(shape) => {
                    cuts += 1;
                    world.terrain.sculpt(shape, Brush::Remove);
                }
            }
            false
        });
    }
}

/// Both fists, each on its own button: hold to store strength (the fist
/// winds back), release to punch, then a moment out and back to the guard.
/// Where the dot is decides the punch (`Combat::punch_kind`). Pressing
/// again while it comes back charges the next one at once.
fn fists_step(c: &mut Combat, held: [bool; 2], dt: f32, world: &mut Strikes, view: &GlobalTransform) {
    let ease = |t: f32| 1.0 - (1.0 - t) * (1.0 - t);
    let sweep = c.hand_offset.normalize_or(Vec2::X);
    let mut punches = Vec::new();
    for (i, &down) in held.iter().enumerate() {
        let mut f = c.fists[i];
        if down && !f.held && matches!(f.phase, StabPhase::Idle | StabPhase::Recovery) {
            f = Fist { phase: StabPhase::Charging, out: f.out, ..default() };
        }
        f.held = down;
        match f.phase {
            StabPhase::Charging => {
                f.winding += dt;
                f.wind = (f.winding / FIST_CHARGE_TIME).min(1.0);
                f.out += (-f.wind - f.out) * (1.0 - (-20.0 * dt).exp());
                // (Followed live, so the wind-up shows what's coming.)
                f.kind = c.punch_kind(i);
                f.sweep = sweep;
                f.lean = (c.hand_offset / HAND_MAX_RADIUS).clamp_length_max(2.0);
                if !down {
                    f.phase = StabPhase::Thrusting;
                    f.timer = 0.0;
                    f.from = f.out;
                    f.power = FIST_TAP + (1.0 - FIST_TAP) * f.wind;
                    f.struck = false;
                }
            }
            StabPhase::Thrusting => {
                let time = if f.kind == PunchKind::Jab { FIST_THRUST_TIME } else { FIST_HOOK_TIME };
                // A hook sends its whole sweep off as it's let go (each
                // part landing as the fist comes round to it).
                if !f.struck && f.kind != PunchKind::Jab {
                    f.struck = true;
                    punches.push(i);
                }
                f.timer += dt / time;
                f.out = f.from + (1.0 - f.from) * ease(f.timer.min(1.0));
                if !f.struck && f.out >= FIST_CONTACT {
                    f.struck = true;
                    punches.push(i);
                }
                if f.timer >= 1.0 {
                    f.phase = StabPhase::Linger;
                    f.timer = FIST_LINGER_TIME;
                }
            }
            StabPhase::Linger => {
                f.timer -= dt;
                if f.timer <= 0.0 {
                    f.phase = StabPhase::Recovery;
                    f.timer = 0.0;
                    f.from = f.out;
                }
            }
            StabPhase::Recovery => {
                f.timer += dt / FIST_RECOVER_TIME;
                f.out = f.from * (1.0 - ease(f.timer.min(1.0)));
                if f.timer >= 1.0 {
                    f.phase = StabPhase::Idle;
                    f.out = 0.0;
                }
            }
            StabPhase::Idle => {}
        }
        c.fists[i] = f;
    }
    // Let go of every wind-up: the dot snaps back to the center.
    if !c.fist_charging() && c.fists.iter().any(|f| f.phase == StabPhase::Thrusting && f.timer < 0.5) {
        c.hand_offset = Vec2::ZERO;
    }
    // A punch in flight throws its force on ahead (the slash trail): a
    // jab's along the crosshair, a hook's round its sweep.
    let eye = view.translation();
    if let Some(i) = (0..2).find(|&i| c.fists[i].phase == StabPhase::Thrusting) {
        let f = c.fists[i];
        let (reach, fade) = c.punch_reach(f.kind, f.wind);
        let local = if f.kind == PunchKind::Jab { Vec3::NEG_Z } else { hook_dir(f.sweep, hook_progress(f.out)) };
        let dir = view.rotation() * local;
        let fist = view.transform_point(fist_pose(c, i));
        let end = world.terrain.raycast(eye, dir, reach + fade).map_or(eye + dir * (reach + fade), |h| h.point);
        c.swept = Some((fist, end));
    }
    for i in punches {
        let fist = view.transform_point(fist_pose(c, i));
        let gust = punch_gust(c, c.fists[i], fist, view);
        c.gusts.push(gust);
        match c.fists[i].kind {
            PunchKind::Jab => jab(c, c.fists[i], world, view),
            PunchKind::Hook | PunchKind::Backhand => hook(c, c.fists[i], world, view),
        }
    }
}

/// A jab lands: along the crosshair line out to its (INT-projected) reach
/// it hits the first thing it meets, weaker with distance, and knocks a
/// small round crater into terrain.
fn jab(c: &mut Combat, f: Fist, world: &mut Strikes, view: &GlobalTransform) {
    let (eye, aim) = (view.translation(), view.rotation() * Vec3::NEG_Z);
    let (reach, fade) = c.punch_reach(PunchKind::Jab, f.wind);
    let range = reach + fade;
    let margin = FIST_HIT_MARGIN * c.carve.max(1.0).sqrt();
    // The nearest target on the line (how far the punch carries to its
    // near side).
    let first = world
        .targets
        .iter()
        .filter(|t| world.owner != Some(t.entity))
        .filter_map(|t| {
            let (center, r) = (t.hittable.center(t.feet), t.hittable.radius);
            let along = (center - eye).dot(aim);
            let (off, _) = crate::query::segment_distance(eye, eye + aim * range, center, center);
            (along > 0.0 && off < r + margin).then_some((t.entity, center, (along - r).max(0.0)))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2));
    if let Some((e, center, d)) = first {
        let strength = falloff(d, reach, fade);
        if strength >= MIN_STRENGTH {
            let crit = c.roll_crit();
            let damage = BASE_ATTACK * JAB_DAMAGE * f.power * c.power * strength * if crit { 2.0 } else { 1.0 };
            let hit = CombatHit { target: e, dir: aim, point: center, from: eye, damage, crit, technique: f.wind >= 0.99, by: world.owner };
            c.launch(d, Landing::Hit(hit));
            c.launch(d, Landing::Puff(eye + aim * d, aim, puff_size(c, f, strength)));
        }
    }
    if let Some(hit) = world.terrain.raycast(eye, aim, range) {
        let strength = falloff(hit.distance, reach, fade);
        let radius = FIST_CRATER * c.carve.max(1.0) * strength * (0.6 + 0.4 * f.power);
        if strength >= MIN_STRENGTH {
            let crater = Shape::Sphere { center: hit.point + aim * radius * 0.35, radius };
            c.launch(hit.distance, Landing::Cut(crater));
            if first.is_none_or(|(_, _, d)| d > hit.distance) {
                c.launch(hit.distance, Landing::Puff(hit.point - aim * 0.05, aim, puff_size(c, f, strength)));
            }
        }
    }
}

/// A hook (or backhand) is let go: its force sweeps a cone across the
/// crosshair toward the dot, out to its short reach. Everything in the cone
/// is hit hard (knocked along the sweep), and the ground it crosses is
/// scooped out in an arc. Each part lands as the fist comes round to it.
fn hook(c: &mut Combat, f: Fist, world: &mut Strikes, view: &GlobalTransform) {
    let (eye, rot) = (view.translation(), view.rotation());
    let (reach, fade) = c.punch_reach(f.kind, f.wind);
    let range = reach + fade;
    let (fwd, side) = (rot * Vec3::NEG_Z, rot * f.sweep.extend(0.0));
    let normal = fwd.cross(side);
    // When the fist reaches `s` of the way round (s after letting go).
    let when = |s: f32| {
        let out = HOOK_WIND_OUT + (1.0 - HOOK_WIND_OUT) * s;
        let e = ((out - f.from) / (1.0 - f.from)).clamp(0.0, 1.0);
        (1.0 - (1.0 - e).sqrt()) * FIST_HOOK_TIME
    };
    let margin = FIST_HIT_MARGIN * c.carve.max(1.0).sqrt();
    for t in world.targets {
        let (e, h) = (t.entity, t.hittable);
        if world.owner == Some(e) {
            continue;
        }
        let center = h.center(t.feet);
        let v = center - eye;
        let (x, y, z) = (v.dot(fwd), v.dot(side), v.dot(normal));
        let flat = x.hypot(y);
        let angle = y.atan2(x);
        let wide = ((h.radius + margin) / flat.max(1e-3)).min(1.0).asin();
        if angle.abs() > HOOK_SPREAD + wide || z.abs() > flat * HOOK_THICKNESS.tan() + h.radius + margin {
            continue;
        }
        let d = (flat - h.radius).max(0.0);
        let strength = falloff(d, reach, fade);
        if strength < MIN_STRENGTH {
            continue;
        }
        let s = ((angle / HOOK_SPREAD + 1.0) * 0.5).clamp(0.0, 1.0);
        let a = (2.0 * s - 1.0) * HOOK_SPREAD;
        let crit = c.roll_crit();
        let damage = BASE_ATTACK * HOOK_DAMAGE * f.power * c.power * strength * if crit { 2.0 } else { 1.0 };
        let hit = CombatHit { target: e, dir: side * a.cos() - fwd * a.sin(), point: center, from: eye, damage, crit, technique: f.wind >= 0.99, by: world.owner };
        c.launch_after(when(s), d, Landing::Hit(hit));
        let dir = (center - eye).normalize_or(fwd);
        c.launch_after(when(s), d, Landing::Puff(center - dir * h.radius, dir, puff_size(c, f, strength)));
    }
    // Rays across the cone; where they meet ground in reach, an arc of
    // scoop, narrow at either end of the sweep.
    let mut prev: Option<Furrow> = None;
    for k in 0..HOOK_RAYS {
        let s = k as f32 / (HOOK_RAYS - 1) as f32;
        let dir = rot * hook_dir(f.sweep, s);
        let here = world.terrain.raycast(eye, dir, range).and_then(|hit| {
            let strength = falloff(hit.distance, reach, fade);
            let taper = (std::f32::consts::PI * (0.15 + 0.7 * s)).sin();
            let half_width = HOOK_SCOOP * c.carve.max(1.0) * strength * (0.6 + 0.4 * f.power) * taper;
            (strength >= MIN_STRENGTH).then_some(Furrow { at: hit.point, normal: hit.normal, into: dir, half_width, depth: half_width * 1.2, d: hit.distance })
        });
        match (prev, here) {
            // Joined on from the last ray (unless it jumped to another surface).
            (Some(a), Some(b)) if a.at.distance(b.at) < 4.0 * a.half_width.max(b.half_width) + 0.5 => {
                let groove = Groove {
                    a: a.at,
                    b: b.at,
                    normal: (a.normal + b.normal).normalize_or(b.normal),
                    into: (a.into + b.into).normalize_or(b.into),
                    half_width: [a.half_width, b.half_width],
                    depth: [a.depth, b.depth],
                };
                c.launch_after(when(s), a.d.max(b.d), Landing::Cut(Shape::Groove(groove)));
            }
            _ => {
                if let Some(b) = here {
                    c.launch_after(when(s), b.d, Landing::Cut(Shape::Sphere { center: b.at + b.into * b.half_width * 0.35, radius: b.half_width }));
                }
            }
        }
        prev = here;
    }
}

/// A stab (spear thrust or sword stab): LMB drags the dot out to pull back;
/// releasing outside the idle radius thrusts at the crosshair (the dot snaps
/// back to center), lingers, then recovers. Releasing inside cancels.
fn stab_step(c: &mut Combat, lmb_held: bool, lmb_pressed: bool, dt: f32, world: &mut Strikes, view: &GlobalTransform) {
    let spec = SPEAR_STAB;
        match c.stab {
            StabPhase::Idle => {
                if lmb_pressed {
                    c.stab = StabPhase::Charging;
                }
            }
            StabPhase::Charging => {
                // Pull back as far as the dot is dragged outside the center dot.
                let excess = (c.hand_offset.length() - spec.idle_radius).max(0.0);
                c.spear_z = -(excess / (spec.charge_radius - spec.idle_radius)).min(1.0) * spec.max_pullback;
                if !lmb_held {
                    if c.hand_offset.length() > spec.idle_radius {
                        c.thrust_start_offset = c.hand_offset;
                        c.thrust_start_z = c.spear_z;
                        c.thrust_timer = 0.0;
                        c.stab = StabPhase::Thrusting;
                        c.hit.clear();
                        c.struck_terrain = false;
                    } else {
                        c.recovery_start_z = c.spear_z;
                        c.thrust_timer = 0.0;
                        c.stab = StabPhase::Recovery;
                    }
                }
            }
            StabPhase::Thrusting | StabPhase::Linger | StabPhase::Recovery => {}
        }
        if c.stab == StabPhase::Thrusting {
            c.thrust_timer += dt / SPEAR_THRUST_TIME;
            let raw = c.thrust_timer.min(1.0);
            let t = 1.0 - (1.0 - raw) * (1.0 - raw);
            // The dot sweeps back to center as the spear drives forward.
            c.hand_offset = c.thrust_start_offset * (1.0 - t);
            c.spear_z = c.thrust_start_z + (spec.thrust_dist - c.thrust_start_z) * t;
            if c.spear_z > 0.0 {
                stab_strike(c, world, view);
            }
            if raw >= 1.0 && c.stab == StabPhase::Thrusting {
                c.hand_offset = Vec2::ZERO;
                c.spear_z = spec.thrust_dist;
                c.thrust_timer = SPEAR_LINGER_TIME;
                c.stab = StabPhase::Linger;
            }
        }
        if c.stab == StabPhase::Linger {
            c.thrust_timer -= dt;
            if c.thrust_timer <= 0.0 {
                c.recovery_start_z = c.spear_z;
                c.thrust_timer = 0.0;
                c.stab = StabPhase::Recovery;
            }
        }
        if c.stab == StabPhase::Recovery {
            // A deeper thrust takes longer to retract.
            let dur = SPEAR_RECOVER_TIME * (c.recovery_start_z.abs() / spec.thrust_dist).max(0.05);
            c.thrust_timer += dt / dur;
            let raw = c.thrust_timer.min(1.0);
            let t = 1.0 - (1.0 - raw) * (1.0 - raw);
            c.spear_z = c.recovery_start_z * (1.0 - t);
            if raw >= 1.0 {
                c.spear_z = 0.0;
                // Still holding LMB: charge the next thrust right away.
                c.stab = if lmb_held { StabPhase::Charging } else { StabPhase::Idle };
            }
        }
}

/// Sword hits while gripped. The steel hits what it passes close to at
/// once (and bounces back off terrain). The slash's force flies out along
/// the aim ray: what the ray sweeps across is hit, weaker with distance,
/// and where it meets terrain it ploughs the groove on. Once per target
/// per grip.
fn sword_strike(c: &mut Combat, dt: f32, world: &mut Strikes, view: &GlobalTransform) {
    let cam_pos = view.translation();
    let (hand_w, blade) = c.blade_line(view);
    let tip = hand_w + blade * SWORD_LENGTH;
    let tip_motion = c.prev_tip.map_or(Vec3::ZERO, |p| tip - p);
    c.prev_tip = Some(tip);
    // How fast the swing is going (the tip, as the arm and the turning
    // body move it).
    let reach = tip - cam_pos;
    if let Some(p) = c.prev_reach {
        let v = (reach - p) / dt.max(1e-4);
        c.swing_velocity += (v - c.swing_velocity) * (1.0 - (-dt / SLASH_SPEED_SMOOTH).exp());
    }
    c.prev_reach = Some(reach);
    if c.spent {
        return;
    }
    // One swing per grip: it ends once it has landed something and slowed
    // to nothing, or swept as far as a swing goes.
    let landed = c.stroke.last.is_some() || !c.hit.is_empty();
    if (landed && c.pace() == 0.0) || c.turned > SLASH_MAX_TURN {
        c.finish_stroke(world.terrain);
        c.spent = true;
        return;
    }
    let pace = c.pace();
    let technique_crit = technique(&c.history, c.time);
    let range = c.range();
    // The aim ray, measured from the hand (where the force sets out).
    let (eye, aim) = c.aim_ray(view);
    c.turned += c.prev_aim.map_or(0.0, |p| p.angle_between(aim));
    c.prev_aim = Some(aim);
    let behind = (hand_w - eye).dot(aim).max(0.0);
    let ray_end = eye + aim * (behind + range);
    let ground = world.terrain.raycast(eye, aim, behind + range);
    let end = ground.as_ref().map_or(ray_end, |h| h.point);
    let prev_end = c.swept.map(|(_, e)| e);
    c.swept = Some((tip, end));
    c.force = c.strength_at((end - eye).dot(aim) - behind);
    let margin = c.force_margin();

    for t in world.targets {
        let (e, h) = (t.entity, t.hittable);
        if c.hit.contains(&e) || world.owner == Some(e) {
            continue;
        }
        let center = h.center(t.feet);
        let (blade_dist, _) = crate::query::segment_distance(hand_w, tip, center, center);
        let steel = center.distance(hand_w) < SWING_HIT_RADIUS || blade_dist < h.radius + BLADE_HIT_MARGIN;
        // The ray's sweep since last frame (from the last end point to
        // this one), so a fast swing doesn't skip past.
        let swept = (0..=3).find_map(|k| {
            let to = prev_end.map_or(end, |p| p.lerp(end, k as f32 / 3.0));
            force_meets(t, eye, to, margin)
        });
        if !steel && swept.is_none() {
            continue;
        }
        let d = match swept {
            Some(at) if !steel => ((at - eye).dot(aim) - behind).max(0.0),
            _ => 0.0,
        };
        let strength = c.strength_at(d) * pace;
        if strength < MIN_STRENGTH {
            continue;
        }
        c.hit.push(e);
        let crit = c.roll_crit();
        let damage = BASE_ATTACK * c.power * strength * if crit { 2.0 } else { 1.0 } * if technique_crit { 1.5 } else { 1.0 };
        let hit = CombatHit { target: e, dir: tip_motion.normalize_or_zero(), point: center, from: cam_pos, damage, crit, technique: technique_crit, by: world.owner };
        c.launch(d, Landing::Hit(hit));
    }

    // The steel itself meets the ground or a wall it isn't cutting (no
    // groove under way): it bounces back. While the force ploughs a
    // groove, the blade cuts on through.
    let cutting = c.stroke.last.is_some() || ground.is_some();
    if !cutting && !c.struck_terrain && tip_motion.length_squared() > 1e-6 && world.terrain.raycast(hand_w, blade, SWORD_LENGTH).is_some() {
        c.struck_terrain = true;
        bounce(c);
        return;
    }

    // Plough the groove on to wherever the ray meets terrain now.
    let Some(hit) = ground else {
        // Off the terrain (or out of range): that groove ends.
        c.finish_stroke(world.terrain);
        return;
    };
    let d = (hit.distance - behind).max(0.0);
    let strength = c.strength_at(d) * pace;
    // A slower swing cuts a narrower groove as well as a shallower one.
    let full = c.groove_half_width() * (0.5 + 0.5 * pace);
    if strength < MIN_STRENGTH {
        c.finish_stroke(world.terrain);
        return;
    }
    // Jumped to another surface (a wall behind a ledge): start afresh.
    if c.stroke.last.is_some_and(|l| l.at.distance(hit.point) > c.groove_half_width() * 6.0 + 1.0) {
        c.finish_stroke(world.terrain);
    }
    // Narrow as the swing sets off, swelling to full width.
    let u = (c.turned / GROOVE_RAMP).clamp(0.0, 1.0);
    let swell = 0.2 + 0.8 * u * u * (3.0 - 2.0 * u);
    // The force flies from the steel's tip to here: the groove is cut that
    // way. Up close the tip can be beside the hit or past it (already in
    // the trunk), so lean on the aim ray (which always enters the surface)
    // the less the tip lies back along it.
    let flight = (hit.point - tip).normalize_or(aim);
    let w = ((flight.dot(aim) - 0.3) / 0.5).clamp(0.0, 1.0);
    let into = aim.lerp(flight, w * w * (3.0 - 2.0 * w)).normalize_or(aim);
    let here = Furrow { at: hit.point, normal: hit.normal, into, half_width: full * swell, depth: GROOVE_DEPTH * c.carve.max(1.0) * strength * swell, d };
    // Cut in stretches of about a half-width (not every frame's sliver).
    match c.stroke.last {
        Some(last) if last.at.distance(here.at) < (here.half_width * 0.75).max(0.08) => c.stroke.pending = Some(here),
        _ => c.plough(here),
    }
}

/// Does a slash's force, flying from `eye` to `to`, meet this target? It
/// meets the body's whole capsule (feet to head, `radius` + `margin`
/// round), not just its middle, so wherever the trail is drawn across a
/// body counts: a level slash over a small slime misses it, one into the
/// ground at its feet doesn't. The point on the force's line nearest it.
pub fn force_meets(t: &Target, eye: Vec3, to: Vec3, margin: f32) -> Option<Vec3> {
    let h = t.hittable;
    let r = h.radius.min(h.height * 0.5);
    let (low, high) = (t.feet + Vec3::Y * r, t.feet + Vec3::Y * (h.height - r).max(r));
    let (on_line, on_body) = crate::query::closest_points(eye, to, low, high);
    (on_line.distance(on_body) < h.radius + margin).then_some(on_line)
}

impl Combat {
    /// How close beside a slash's force a body can be and still be hit
    /// (beyond its own radius): wider with STR.
    pub fn force_margin(&self) -> f32 {
        BLADE_HIT_MARGIN * self.carve.max(1.0).sqrt()
    }
}

// ── Punch air ──────────────────────────────────────────────────────────────
/// A punch's air slows to a stop at this rate (1/s): it gets most of the
/// way in a quarter second.
const GUST_DRAG: f32 = 11.0;

/// How much stronger than average a wielder's STR projects (0 at average).
fn might(c: &Combat) -> f32 {
    (c.carve - 1.0).max(0.0)
}

/// The air a punch throws as it's let go, out along its (INT-projected)
/// reach. A jab drives a narrow cone of air straight down the crosshair,
/// with shock rings spreading round it at intervals along the way (more,
/// wider rings the stronger it is: at high STR a tunnel of them out to
/// where it lands). A hook fans a crescent of air round its sweep.
fn punch_gust(c: &Combat, f: Fist, fist: Vec3, view: &GlobalTransform) -> Gust {
    let (eye, rot) = (view.translation(), view.rotation());
    let (reach, _) = c.punch_reach(f.kind, f.wind);
    let strong = might(c);
    let mut rng = Rng((hash(fist) * 1e6) as u32 | 1);
    let k = GUST_DRAG;
    let mut motes = Vec::new();
    if f.kind == PunchKind::Jab {
        // From the fist to the crosshair at full reach.
        let target = eye + rot * Vec3::NEG_Z * reach;
        let aim = (target - fist).normalize_or(rot * Vec3::NEG_Z);
        let dist = fist.distance(target);
        let (u, v) = aim.any_orthonormal_pair();
        let core = (4.0 + 10.0 * strong * f.power).min(24.0) as usize;
        for _ in 0..core {
            let dir = (aim + (u * rng.range(-1.0, 1.0) + v * rng.range(-1.0, 1.0)) * 0.05).normalize();
            motes.push((fist, dir * dist * k * rng.range(0.5, 1.0)));
        }
        let rings = (1.0 + 4.0 * strong * f.power).round().clamp(1.0, 6.0) as usize;
        let per = (14.0 + 10.0 * strong).min(28.0) as usize;
        // (Spaced out along the line from half a meter past the fist, so
        // none blooms right in the wielder's face.)
        let near = 0.5f32.min(dist * 0.9);
        for i in 0..rings {
            let t = (i + 1) as f32 / rings as f32;
            let at = fist + aim * (near + (dist * 0.9 - near) * t);
            let r = (0.1 + 0.12 * strong) * (0.6 + 0.4 * f.power) * (0.5 + 0.7 * t);
            let spin = rng.range(0.0, std::f32::consts::TAU);
            for j in 0..per {
                let a = spin + j as f32 / per as f32 * std::f32::consts::TAU;
                let out = u * a.cos() + v * a.sin();
                motes.push((at + out * r * 0.25, (out * r * 0.75 + aim * dist * 0.1) * k));
            }
        }
    } else {
        let n = (10.0 + 14.0 * strong * f.power).min(32.0) as usize;
        for j in 0..n {
            let s = j as f32 / (n - 1) as f32;
            let dir = rot * hook_dir(f.sweep, s);
            let from = eye + dir * FIST_EXTEND;
            motes.push((from, dir * (reach - FIST_EXTEND).max(0.2) * k * rng.range(0.6, 1.0)));
        }
    }
    Gust { motes, life: 0.32, drag: k, size: (0.018 + 0.012 * strong) * (0.7 + 0.3 * f.power) }
}

/// How big a punch's air bursts where it lands.
fn puff_size(c: &Combat, f: Fist, strength: f32) -> f32 {
    (1.0 + 1.2 * might(c)) * (0.5 + 0.5 * f.power) * strength.sqrt()
}

/// A punch's air bursting where it lands: a ring blasting out flat round
/// the blow, and a little blown back.
fn puff(at: Vec3, dir: Vec3, size: f32) -> Gust {
    let (u, v) = dir.any_orthonormal_pair();
    let mut rng = Rng((hash(at) * 1e6) as u32 | 1);
    let k = GUST_DRAG;
    let n = (10.0 + 8.0 * size).min(28.0) as usize;
    let r = 0.18 * size;
    let mut motes = Vec::new();
    for j in 0..n {
        let a = j as f32 / n as f32 * std::f32::consts::TAU + rng.range(-0.2, 0.2);
        let out = u * a.cos() + v * a.sin();
        motes.push((at, (out * r * rng.range(0.8, 1.2) + dir * r * 0.25) * k));
    }
    for _ in 0..n / 3 {
        let out = (u * rng.range(-1.0, 1.0) + v * rng.range(-1.0, 1.0)) * 0.6;
        motes.push((at, (out - dir) * r * 0.6 * k));
    }
    Gust { motes, life: 0.28, drag: k, size: 0.012 + 0.008 * size }
}

/// Blow out every wielder's punch air.
fn send_gusts(mut combat: ResMut<Combat>, mut armed: Query<&mut crate::armed::Armed>, mut gusts: MessageWriter<Gust>) {
    gusts.write_batch(combat.gusts.drain(..));
    for mut a in &mut armed {
        if !a.combat.gusts.is_empty() {
            gusts.write_batch(a.combat.gusts.drain(..));
        }
    }
}

/// A slash's trail is sampled about this often along the way its force's
/// far end sweeps (m), so a fast swing still draws a smooth line...
const TRAIL_SPACING: f32 = 0.12;
/// ...each point shows once the force gets there, swelling to full
/// thickness over this long (s)...
const TRAIL_SWELL: f32 = 0.05;
/// ...and stays while the slash goes on (but no longer than this, s, so a
/// long wild swing doesn't paint the whole sky).
const TRAIL_HOLD: f32 = 0.5;
/// Once the slash ends (no new point for this long, s)...
const TRAIL_CLOSE: f32 = 0.04;
/// ...the whole line thins away over this long (s)...
const TRAIL_FADE: f32 = 0.14;
/// ...oldest first: the newest end goes this much later (s), so the line
/// draws off the way it was drawn.
const TRAIL_STAGGER: f32 = 0.1;
/// The line's half-thickness at average STR (m).
const TRAIL_HALF_WIDTH: f32 = 0.03;

/// One point of a slash's trail: where the force lands as the slash
/// passes (out along the aim ray from the steel's tip).
#[derive(Clone, Copy, Debug)]
struct TrailPoint {
    at: Vec3,
    /// Seconds until the force gets there (negative once it has).
    flight: f32,
    age: f32,
    /// How strong the force still is there (0..1): out past the slash's
    /// reach, where it weakens, the line thins with it.
    force: f32,
}

impl TrailPoint {
    /// Has the force got there yet?
    fn arrived(&self) -> bool {
        self.age >= self.flight
    }

    /// How far it has thinned away (0..1), `s` of the way from the line's
    /// oldest end to its newest, its slash ended `idle` s ago.
    fn faded(&self, s: f32, idle: f32) -> f32 {
        let held = self.age - self.flight - TRAIL_SWELL - TRAIL_HOLD;
        let closed = idle - TRAIL_CLOSE - TRAIL_STAGGER * s;
        (held.max(closed) / TRAIL_FADE).clamp(0.0, 1.0)
    }

    /// How thick it is now (0..1).
    fn thickness(&self, s: f32, idle: f32) -> f32 {
        let swell = ((self.age - self.flight) / TRAIL_SWELL).clamp(0.0, 1.0);
        (0.3 + 0.7 * swell) * (1.0 - self.faded(s, idle)) * (0.15 + 0.85 * self.force)
    }
}

/// A slash's force flying out: one thin white line a slash (a grip),
/// running the whole way it sweeps, drawn where the force lands.
#[derive(Component, Debug)]
pub struct SlashTrail {
    points: Vec<TrailPoint>,
    /// Its half-thickness at full size (m).
    width: f32,
    /// Seconds since its slash last added to it.
    idle: f32,
    /// Its mesh, once there's a line to draw.
    mesh: Option<Handle<Mesh>>,
}

#[derive(Resource)]
struct TrailAssets {
    material: Handle<StandardMaterial>,
}

/// The trails' glow.
fn trail_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let material = materials.add(StandardMaterial { base_color: Color::linear_rgb(2.6, 3.4, 4.0), unlit: true, cull_mode: None, ..default() });
    commands.insert_resource(TrailAssets { material });
}

/// Send every moving slash's force flying: its trail gains points where the
/// aim ray meets a surface (or the force dies away at range: so it shows
/// how far INT reaches), all the way along the sweep, each showing once
/// the force has flown there from the steel's tip. One trail a grip.
/// Thicker with STR.
fn slash_trails(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<TrailAssets>,
    mut combat: ResMut<Combat>,
    mut armed: Query<&mut crate::armed::Armed, Without<crate::human::PlayerBody>>,
    mut trails: Query<&mut SlashTrail>,
) {
    let _t = crate::profile::scope("combat: slash_trails");
    let dt = time.delta_secs().max(1e-4);
    for c in std::iter::once(&mut *combat).chain(armed.iter_mut().map(|a| &mut a.into_inner().combat)) {
        let (Some((tip1, end1)), Some((tip0, end0))) = (c.swept, c.prev_swept) else { continue };
        let (force0, force1) = (c.prev_force, c.force);
        // Only a moving slash throws its force.
        let speed = (tip1.distance(tip0) / dt).max(end1.distance(end0) / dt);
        if c.pace() == 0.0 || speed < 2.0 {
            continue;
        }
        // From last frame's sample to this one, spread over the frame (so
        // `draw_trails` brings each to the age it would have been).
        let steps = (end1.distance(end0) / TRAIL_SPACING).ceil().clamp(1.0, 24.0) as usize;
        let sample = |k: usize| {
            let s = k as f32 / steps as f32;
            let (from, at) = (tip0.lerp(tip1, s), end0.lerp(end1, s));
            TrailPoint { at, flight: from.distance(at) / WAVE_SPEED, age: -dt * s, force: force0 + (force1 - force0) * s }
        };
        match c.trail.and_then(|e| trails.get_mut(e).ok()) {
            Some(mut trail) => {
                trail.points.extend((1..=steps).map(sample));
                trail.idle = 0.0;
            }
            None => {
                let trail = SlashTrail { points: (0..=steps).map(sample).collect(), width: TRAIL_HALF_WIDTH * (0.6 + 0.4 * c.carve.max(1.0)), idle: 0.0, mesh: None };
                let e = commands.spawn((trail, MeshMaterial3d(assets.material.clone()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, NoFrustumCulling)).id();
                c.trail = Some(e);
            }
        }
    }
}

/// Trails show their points as the force reaches them, and thin away once
/// their slash ends; each is drawn as a ribbon facing the camera, pointed
/// at both ends.
fn draw_trails(
    mut commands: Commands,
    time: Res<Time>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut trails: Query<(Entity, &mut SlashTrail, &mut Visibility)>,
) {
    let dt = time.delta_secs();
    let cam = cams.iter().next().map_or(Vec3::ZERO, |g| g.translation());
    for (e, mut trail, mut vis) in &mut trails {
        trail.idle += dt;
        for p in &mut trail.points {
            p.age += dt;
        }
        // Drop what's thinned away (keeping the last gone point, so the
        // line still tapers off from there).
        let (count, idle) = (trail.points.len(), trail.idle);
        let along = |i: usize| i as f32 / (count - 1).max(1) as f32;
        let gone = trail.points.iter().enumerate().take_while(|(i, p)| p.faded(along(*i), idle) >= 1.0).count();
        if gone == count {
            commands.entity(e).despawn();
            continue;
        }
        let line: Vec<(Vec3, f32)> = trail.points.iter().enumerate().skip(gone.saturating_sub(1)).filter(|(_, p)| p.arrived()).map(|(i, p)| (p.at, p.thickness(along(i), idle))).collect();
        trail.points.drain(..gone.saturating_sub(1));
        let n = line.len();
        let mut b = MeshBuilder::new();
        let edge = |i: usize| {
            let (at, k) = line[i];
            let along = line[(i + 1).min(n - 1)].0 - line[i.saturating_sub(1)].0;
            let side = along.cross(at - cam).normalize_or_zero();
            // Pointed at both ends.
            let s = i as f32 / (n - 1) as f32;
            let taper = (4.0 * s * (1.0 - s)).sqrt();
            let h = trail.width * k * taper;
            (at + side * h, at - side * h)
        };
        if n >= 2 {
            let mut last = edge(0);
            for i in 1..n {
                let next = edge(i);
                b.tri(last.0, next.0, next.1, cam, Color::WHITE);
                b.tri(last.0, next.1, last.1, cam, Color::WHITE);
                last = next;
            }
        }
        // (Nothing to draw yet, or thinned to nothing: an empty mesh can't
        // be uploaded.)
        if b.is_empty() {
            *vis = Visibility::Hidden;
            continue;
        }
        match &trail.mesh {
            Some(mesh) => {
                if let Some(mut m) = meshes.get_mut(mesh) {
                    *m = b.build();
                }
            }
            None => {
                let mesh = meshes.add(b.build());
                commands.entity(e).insert(Mesh3d(mesh.clone()));
                trail.mesh = Some(mesh);
            }
        }
        *vis = Visibility::Inherited;
    }
}

/// Where a slash would plough: a ring where the aim ray meets a surface
/// within range, the groove's full width, fainter as the force weakens.
/// And what it would hit: a gold ring round every body the force would
/// meet if it flew now (the same test the slash uses, `force_meets`), bright
/// within reach, fading out to the end of its range; nothing past it.
fn aim_marker(
    combat: Res<Combat>,
    terrain: Res<Terrain>,
    players: Query<(&FirstPerson, &Transform)>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), (Without<FirstPerson>, Without<crate::dungeon::Mob>, Without<crate::dungeon::Core>)>,
    mut gizmos: Gizmos,
) {
    let _t = crate::profile::scope("combat: aim_marker");
    let c = &*combat;
    if !c.enabled || c.weapon != WeaponKind::Sword || c.swing == SwingPhase::ParryRecovery {
        return;
    }
    let Ok((fp, feet)) = players.single() else { return };
    let view = fp.eye(feet);
    let (eye, aim) = c.aim_ray(&view);
    let (hand, _) = c.blade_line(&view);
    let behind = (hand - eye).dot(aim).max(0.0);
    let ground = terrain.raycast(eye, aim, behind + c.range());
    let end = ground.as_ref().map_or(eye + aim * (behind + c.range()), |h| h.point);
    let margin = c.force_margin();
    for t in snapshot_targets(&targets) {
        let Some(at) = force_meets(&t, eye, end, margin) else { continue };
        let strength = c.strength_at((at - eye).dot(aim) - behind);
        if strength < MIN_STRENGTH {
            continue;
        }
        let center = t.hittable.center(t.feet);
        let facing = Quat::from_rotation_arc(Vec3::Z, (eye - center).normalize_or(Vec3::Z));
        gizmos.circle(Isometry3d::new(center, facing), t.hittable.radius + 0.05, Color::srgba(1.0, 0.82, 0.3, 0.25 + 0.65 * strength));
    }
    let Some(hit) = ground else { return };
    let strength = c.strength_at(hit.distance - behind);
    if strength < MIN_STRENGTH {
        return;
    }
    let radius = c.groove_half_width();
    let at = Isometry3d::new(hit.point + hit.normal * 0.03, Quat::from_rotation_arc(Vec3::Z, hit.normal));
    gizmos.circle(at, radius, Color::srgba(1.0, 1.0, 1.0, 0.3 + 0.5 * strength));
}

/// Knock the gripped blade back: the hand is pushed against its recent motion.
fn bounce(c: &mut Combat) {
    let vel = hand_velocity(&c.history, c.time);
    let dir = if vel.length() > 0.01 { -vel.normalize() } else { (-c.hand_offset).normalize_or(Vec2::NEG_Y) };
    let end = (c.hand_offset + dir * PARRY_BOUNCE_DIST).clamp_length_max(HAND_MAX_RADIUS_GRIPPED);
    c.bounce_start = c.hand_offset;
    c.bounce_end = end;
    c.parry_timer = PARRY_BOUNCE_DURATION;
    c.swing = SwingPhase::ParryRecovery;
    c.locked_sword = None;
}

/// Stab hits during the thrust: the shaft passing (in plan view) within the
/// stab's hit radius of a target, plus terrain punctures.
fn stab_strike(c: &mut Combat, world: &mut Strikes, view: &GlobalTransform) {
    let spec = SPEAR_STAB;
    let cam_pos = view.translation();
    let (_, _, hand) = arm_positions(c.elbow_angle, c.hand_offset);
    let hand_w = view.transform_point(hand + Vec3::NEG_Z * c.spear_z);
    let dir = view.rotation() * tip_dir(c.hand_offset, spec.length);
    // The thrust strikes out past the point with INT.
    let tip = hand_w + dir * spec.length * c.extent.max(1.0);
    // Deep pull = technique; near full extension = crit.
    let technique = -c.thrust_start_z / spec.max_pullback >= 0.80;
    let crit = c.spear_z >= spec.thrust_dist * 0.80;
    let mult = if technique { 3.0 } else if crit { 2.0 } else { 1.0 };

    let (a, b) = (hand_w.xz(), tip.xz());
    for t in world.targets {
        let (e, h) = (t.entity, t.hittable);
        if c.hit.contains(&e) || world.owner == Some(e) {
            continue;
        }
        let p = t.feet.xz();
        let ab = b - a;
        let u = if ab.length_squared() > 1e-4 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        if (a + ab * u).distance(p) < spec.hit_radius + h.radius * 0.5 {
            c.hit.push(e);
            world.hits.push(CombatHit { target: e, dir, point: h.center(t.feet), from: cam_pos, damage: BASE_ATTACK * mult * c.power, crit: crit || technique, technique, by: world.owner });
        }
    }
    if !c.struck_terrain
        && let Some(hit) = world.terrain.raycast(hand_w, dir, spec.length) {
            world.terrain.sculpt(Shape::Sphere { center: hit.point - hit.normal * 0.04, radius: 0.15 * c.carve }, Brush::Remove);
            c.struck_terrain = true;
        }
}

// ── Viewmodel ──────────────────────────────────────────────────────────────

/// Place a unit +Y segment mesh to span `a` → `b`.
fn span(tf: &mut Transform, a: Vec3, b: Vec3) {
    let d = b - a;
    tf.translation = a;
    tf.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
    tf.scale = Vec3::new(1.0, d.length().max(1e-4), 1.0);
}

fn pose_viewmodel(
    combat: Res<Combat>,
    view: Option<Res<ViewAssets>>,
    bodies: Query<(), With<crate::human::PlayerBody>>,
    mut parts: Query<(&ViewPart, &mut Transform, &mut Visibility, &mut Mesh3d)>,
) {
    let c = &*combat;
    // With a body, its own arm and weapon are what you see (the same pose
    // seen from outside); the viewmodel only draws the bow and its string.
    let bodied = !bodies.is_empty();
    let (_, elbow, hand_base) = arm_positions(c.elbow_angle, c.hand_offset);
    let hand = if c.weapon == WeaponKind::Spear { hand_base + Vec3::NEG_Z * c.spear_z } else { hand_base };
    let pull = if c.bow == BowPhase::Drawing { c.charge } else { 0.0 } * BOW_PULL;
    // Bow held upright facing forward; the string's nock pulls back toward the camera.
    let bow_rot = Quat::IDENTITY;
    let tip_up = hand + bow_rot * BOW_TIP;
    let tip_down = hand + bow_rot * (BOW_TIP * Vec3::new(1.0, -1.0, 1.0));
    let nock = hand + Vec3::new(-0.01, 0.0, 0.02 + pull);

    for (part, mut tf, mut vis, mut mesh) in &mut parts {
        let shown = c.enabled
            && match part {
                ViewPart::Sword => c.weapon == WeaponKind::Sword && !bodied,
                ViewPart::Spear => c.weapon == WeaponKind::Spear && !bodied,
                ViewPart::Bow | ViewPart::DrawArm | ViewPart::StringUpper | ViewPart::StringLower => c.weapon == WeaponKind::Bow,
                ViewPart::NockedArrow => c.weapon == WeaponKind::Bow && c.bow == BowPhase::Drawing,
                ViewPart::Forearm => !bodied,
            };
        *vis = if shown { Visibility::Inherited } else { Visibility::Hidden };
        if !shown {
            continue;
        }
        match part {
            ViewPart::Forearm => span(&mut tf, elbow, hand),
            ViewPart::Sword | ViewPart::Spear => {
                // Steel or a branch.
                if let Some(view) = &view {
                    let set = if *part == ViewPart::Sword { &view.swords } else { &view.spears };
                    let want = &set[(c.grade == Grade::Wood) as usize];
                    if mesh.0 != *want {
                        mesh.0 = want.clone();
                    }
                }
                let (at, rot) = weapon_pose(c);
                tf.translation = at;
                tf.rotation = rot;
                tf.scale = Vec3::ONE;
            }
            ViewPart::Bow => {
                tf.translation = hand;
                tf.rotation = bow_rot;
                tf.scale = Vec3::ONE;
            }
            ViewPart::DrawArm => {
                // The draw hand holds the nock; its elbow trails back and out.
                let draw_elbow = nock + Vec3::new(0.16, -0.12, 0.2);
                span(&mut tf, draw_elbow, nock);
            }
            ViewPart::StringUpper => span(&mut tf, nock, tip_up),
            ViewPart::StringLower => span(&mut tf, nock, tip_down),
            ViewPart::NockedArrow => {
                tf.translation = nock;
                tf.rotation = Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_Z);
                tf.scale = Vec3::ONE;
            }
        }
    }
}

// ── Arrows ─────────────────────────────────────────────────────────────────

fn fly_arrows(
    mut commands: Commands,
    time: Res<Time>,
    terrain: Res<Terrain>,
    mut arrows: Query<(Entity, &mut Arrow, &mut Transform)>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), (Without<FirstPerson>, Without<crate::dungeon::Core>)>,
    players: Query<(Entity, &GlobalTransform), With<FirstPerson>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs().min(0.05);
    let (shooter_entity, shooter) = players.single().map(|(e, t)| (Some(e), t.translation())).unwrap_or_default();
    for (e, mut a, mut tf) in &mut arrows {
        a.life -= dt;
        if a.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if a.stuck {
            continue;
        }
        a.vel.y -= ARROW_GRAVITY * dt;
        let step = a.vel * dt;
        let from = tf.translation;
        // Into the ground or a wall: stick there.
        if let Some(hit) = terrain.raycast(from, step.normalize_or(Vec3::NEG_Y), step.length()) {
            tf.translation = hit.point - step.normalize_or_zero() * 0.25;
            a.stuck = true;
            a.life = ARROW_STUCK_TIME;
            continue;
        }
        tf.translation += step;
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, a.vel.normalize_or(Vec3::Y));
        for (t, gt, h) in targets.iter() {
            if a.hit.contains(&t) {
                continue;
            }
            let center = h.center(gt.translation());
            if tf.translation.distance(center) < ARROW_HIT_RADIUS + h.radius * 0.5 {
                a.hit.push(t);
                hits.write(CombatHit { target: t, dir: a.vel.normalize_or_zero(), point: center, from: shooter, damage: a.damage, crit: false, technique: a.full, by: shooter_entity });
                commands.entity(e).despawn();
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A player's slash at flat ground 1.2 m below the eye, looking `pitch`
    /// rad down: grip with the dot out left, then drag right (the camera
    /// turning with it, as it does while engaged), and let go. Returns the
    /// world positions of everything carved away.
    fn plough(carve: f32, pitch: f32) -> Vec<Vec3> {
        plough_with(carve, pitch, false)
    }

    /// `plough`, with a post (a trunk) standing just ahead of the eye.
    fn plough_with(carve: f32, pitch: f32, post: bool) -> Vec<Vec3> {
        plough_over(carve, pitch, post, None, Grade::Steel)
    }

    /// A level sweep at average STR with a sword of `grade`, over (and into
    /// a wall of) `floor`.
    fn plough_graded(grade: Grade, pitch: f32, floor: Option<crate::field::MaterialId>) -> Vec<Vec3> {
        plough_over(grade.carve(), pitch, false, floor, grade)
    }

    /// `plough_with` over ground made of `floor` (default soil).
    fn plough_over(carve: f32, pitch: f32, post: bool, floor: Option<crate::field::MaterialId>, grade: Grade) -> Vec<Vec3> {
        let input = |frame: usize| match frame {
            0..20 => (Vec2::new(-12.0, 0.0), false),
            20..70 => (Vec2::new(14.0, 0.0), true),
            _ => (Vec2::ZERO, false),
        };
        swing_through(carve, pitch, post, floor, grade, 120, input)
    }

    /// `plough_over`, with the mouse and LMB each frame (for `frames`) from `input`.
    fn swing_through(carve: f32, pitch: f32, post: bool, floor: Option<crate::field::MaterialId>, grade: Grade, frames: usize, input: impl Fn(usize) -> (Vec2, bool)) -> Vec<Vec3> {
        use crate::generate::Flat;
        use crate::mesher::MeshSettings;
        let palette = crate::palette::Palette::default();
        let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: -1.2 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        if post {
            let post = Shape::Box { center: Vec3::new(0.0, 0.0, -1.3), half: Vec3::new(0.3, 1.5, 0.3), rotation: Quat::IDENTITY };
            terrain.sculpt(post, Brush::Add(crate::palette::mat::BARK));
            terrain.carved.clear();
        }
        if let Some(m) = floor {
            terrain.sculpt(Shape::Box { center: Vec3::new(0.0, -1.2, -2.0), half: Vec3::new(4.0, 1.0, 3.5), rotation: Quat::IDENTITY }, Brush::Paint(m));
            // And a wall of it ahead, for level swings.
            terrain.sculpt(Shape::Box { center: Vec3::new(0.0, 0.0, -1.6), half: Vec3::new(3.0, 1.5, 0.4), rotation: Quat::IDENTITY }, Brush::Add(m));
            terrain.carved.clear();
        }
        // (A wielder as clever as strong: INT carries the slash as far as
        // STR makes it carve.)
        let mut c = Combat { enabled: true, carve, extent: carve, grade, ..default() };
        let (dt, mut yaw) = (1.0 / 60.0, 0.0f32);
        let look = 0.0022 * ENGAGED_LOOK_SCALE;
        for frame in 0..frames {
            let (mouse, lmb) = input(frame);
            if lmb {
                yaw -= mouse.x * look;
            }
            let view = GlobalTransform::from(Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, yaw, -pitch, 0.0)));
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
            c.step(WieldInput { mouse, lmb, rmb: false, strafe: 0.0 }, dt, &view, &mut world);
        }
        terrain.carved.iter().flat_map(|d| d.samples.iter().map(|(p, _)| *p)).collect()
    }

    /// What a punch did: hits, everything carved away, how far out each
    /// fist got, and what it threw.
    struct Thrown {
        hits: Vec<CombatHit>,
        carved: Vec<Vec3>,
        furthest: [f32; 2],
        kind: PunchKind,
    }

    impl Thrown {
        fn damage(&self) -> f32 {
            self.hits.iter().map(|h| h.damage).sum()
        }
    }

    /// Throw one punch with `button` (0 left, 1 right), held `hold` frames
    /// while the mouse drags the dot `drag` px a frame for the first 10.
    /// It's thrown level at `targets` (centers at eye height, (x, z) from
    /// the eye) or, with `floor` set, at flat ground that far below,
    /// looking `pitch` rad down.
    fn punch_with(carve: f32, button: usize, hold: usize, drag: Vec2, targets: &[Vec2], floor: Option<f32>, pitch: f32) -> Thrown {
        use crate::generate::Flat;
        use crate::mesher::MeshSettings;
        let palette = crate::palette::Palette::default();
        let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: floor.map_or(-30.0, |f| -f) }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        let hittable = Hittable { radius: 0.3, height: 1.8 };
        let mut world_ids = World::new();
        let targets: Vec<Target> = targets.iter().map(|p| Target { entity: world_ids.spawn_empty().id(), feet: Vec3::new(p.x, -hittable.height * 0.43, p.y), hittable }).collect();
        let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(-pitch)));
        let mut c = Combat { enabled: true, ..default() };
        c.equip(WeaponKind::Fists);
        c.carve = carve;
        c.extent = carve;
        let (mut hits, mut furthest, mut kind) = (Vec::new(), [0.0f32; 2], PunchKind::Jab);
        for frame in 0..hold + 40 {
            let held = frame < hold;
            if held {
                kind = c.punch_kind(button);
            }
            let (mut arrows, mut out) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &targets, owner: None, hits: &mut out, arrows: &mut arrows };
            let mouse = if frame < 10 { drag } else { Vec2::ZERO };
            c.step(WieldInput { mouse, lmb: held && button == 0, rmb: held && button == 1, ..default() }, 1.0 / 60.0, &view, &mut world);
            hits.extend(out);
            for i in 0..2 {
                furthest[i] = furthest[i].max(c.fists[i].out);
            }
        }
        Thrown { hits, carved: terrain.carved.iter().flat_map(|d| d.samples.iter().map(|(p, _)| *p)).collect(), furthest, kind }
    }

    /// A jab held 25 frames at a target `dist` m ahead or, with `ground`,
    /// straight down at flat ground that far below: (damage, carved, furthest).
    fn throw_punch(carve: f32, button: usize, dist: f32, ground: bool) -> (f32, Vec<Vec3>, [f32; 2]) {
        let t = if ground {
            punch_with(carve, button, 25, Vec2::ZERO, &[], Some(dist), std::f32::consts::FRAC_PI_2)
        } else {
            punch_with(carve, button, 25, Vec2::ZERO, &[Vec2::new(0.0, -dist)], None, 0.0)
        };
        (t.damage(), t.carved, t.furthest)
    }

    /// Dragging the dot this many px a frame (for 10 frames) takes it well
    /// out of the ring.
    const OUT_LEFT: Vec2 = Vec2::new(-32.0, 0.0);
    const OUT_RIGHT: Vec2 = Vec2::new(32.0, 0.0);

    #[test]
    fn holding_longer_stores_a_harder_punch() {
        let ahead = [Vec2::new(0.0, -0.9)];
        let tap = punch_with(1.0, 1, 3, Vec2::ZERO, &ahead, None, 0.0).damage();
        let held = punch_with(1.0, 1, 60, Vec2::ZERO, &ahead, None, 0.0).damage();
        assert!(tap > 0.0 && held > tap * 2.0, "tap {tap}, held {held}");
        // ...and carries it a little further.
        let far = [Vec2::new(0.0, -1.95)];
        assert_eq!(punch_with(1.0, 1, 3, Vec2::ZERO, &far, None, 0.0).damage(), 0.0, "a tap reached 1.95 m");
        assert!(punch_with(1.0, 1, 60, Vec2::ZERO, &far, None, 0.0).damage() > 0.0, "a full charge didn't reach 1.95 m");
    }

    #[test]
    fn the_dot_picks_jab_hook_or_backhand() {
        let kind = |button, drag| punch_with(1.0, button, 30, drag, &[], None, 0.0).kind;
        assert_eq!(kind(1, Vec2::ZERO), PunchKind::Jab);
        // Right fist: dot left (across) hooks, dot right backhands.
        assert_eq!(kind(1, OUT_LEFT), PunchKind::Hook);
        assert_eq!(kind(1, OUT_RIGHT), PunchKind::Backhand);
        // And mirrored for the left.
        assert_eq!(kind(0, OUT_RIGHT), PunchKind::Hook);
        assert_eq!(kind(0, OUT_LEFT), PunchKind::Backhand);
    }

    #[test]
    fn the_wound_fist_follows_the_dot_smoothly_across_jab_and_hook() {
        let view = GlobalTransform::IDENTITY;
        let mut terrain = Terrain::new(std::sync::Arc::new(crate::generate::Flat { height: -30.0 }), crate::mesher::MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        let mut c = Combat { enabled: true, ..default() };
        c.equip(WeaponKind::Fists);
        let (mut prev, mut worst, mut kinds) = (None, 0.0f32, Vec::new());
        // Charge the right fist, then sweep the dot slowly from far left,
        // through the ring, out to the far right.
        for frame in 0..140 {
            let mouse = match frame {
                0..40 => Vec2::new(-10.0, 0.0),
                40..140 => Vec2::new(8.0, 0.0),
                _ => Vec2::ZERO,
            };
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
            c.step(WieldInput { mouse, rmb: true, ..default() }, 1.0 / 60.0, &view, &mut world);
            let at = fist_pose(&c, 1);
            if frame > 30 {
                worst = worst.max(prev.map_or(0.0, |p: Vec3| p.distance(at)));
                kinds.push(c.punch_kind(1));
            }
            prev = Some(at);
        }
        assert!(kinds.contains(&PunchKind::Hook) && kinds.contains(&PunchKind::Jab) && kinds.contains(&PunchKind::Backhand), "{kinds:?}");
        assert!(worst < 0.01, "the fist jumped {worst:.3} m in a frame");
    }

    #[test]
    fn a_hook_sweeps_a_cone_up_close_that_a_jab_does_not() {
        // Two foes beside each other, close, either side of the crosshair.
        let pair = [Vec2::new(-0.55, -0.6), Vec2::new(0.55, -0.6)];
        let hook = punch_with(1.0, 1, 60, OUT_LEFT, &pair, None, 0.0);
        assert_eq!(hook.hits.len(), 2, "a hook should catch both");
        // Knocked along the sweep (right to left).
        assert!(hook.hits.iter().all(|h| h.dir.x < 0.0), "{:?}", hook.hits.iter().map(|h| h.dir).collect::<Vec<_>>());
        assert!(punch_with(1.0, 1, 60, Vec2::ZERO, &pair, None, 0.0).hits.is_empty(), "a jab hit off its line");
        // A jab only ever hits the first thing on its line.
        let line = [Vec2::new(0.0, -0.8), Vec2::new(0.0, -1.0)];
        assert_eq!(punch_with(4.6, 1, 60, Vec2::ZERO, &line, None, 0.0).hits.len(), 1);
    }

    #[test]
    fn a_hook_hits_hardest_and_a_jab_reaches_further() {
        let ahead = [Vec2::new(0.0, -0.8)];
        let jab = punch_with(1.0, 1, 60, Vec2::ZERO, &ahead, None, 0.0).damage();
        let hook = punch_with(1.0, 1, 60, OUT_LEFT, &ahead, None, 0.0).damage();
        let backhand = punch_with(1.0, 1, 60, OUT_RIGHT, &ahead, None, 0.0).damage();
        assert!(hook > jab * 1.3, "jab {jab}, hook {hook}");
        assert!((hook - backhand).abs() < 1e-3, "hook {hook}, backhand {backhand}");
        let far = [Vec2::new(0.0, -1.7)];
        assert!(punch_with(1.0, 1, 60, Vec2::ZERO, &far, None, 0.0).damage() > 0.0, "a jab didn't reach 1.7 m");
        assert_eq!(punch_with(1.0, 1, 60, OUT_LEFT, &far, None, 0.0).damage(), 0.0, "a hook reached 1.7 m");
    }

    #[test]
    fn a_hook_scoops_an_arc_where_a_jab_knocks_a_dent() {
        // Ground below, looking down at it (strong enough that both are
        // bigger than a voxel).
        let hook = punch_with(2.5, 1, 60, OUT_LEFT, &[], Some(1.0), 0.9);
        let jab = punch_with(2.5, 1, 60, Vec2::ZERO, &[], Some(1.0), 0.9);
        assert!(!hook.carved.is_empty() && !jab.carved.is_empty(), "hook {}, jab {}", hook.carved.len(), jab.carved.len());
        let span = |c: &[Vec3]| c.iter().map(|p| p.x).fold(f32::MIN, f32::max) - c.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        assert!(span(&hook.carved) > span(&jab.carved) * 1.5, "hook {:.2} m across, jab {:.2}", span(&hook.carved), span(&jab.carved));
    }

    #[test]
    fn each_button_throws_its_own_fist() {
        let (_, _, out) = throw_punch(1.0, 1, 1.0, false);
        assert!(out[1] > 0.95 && out[0] == 0.0, "RMB: {out:?}");
        let (_, _, out) = throw_punch(1.0, 0, 1.0, false);
        assert!(out[0] > 0.95 && out[1] == 0.0, "LMB: {out:?}");
    }

    #[test]
    fn a_punch_reaches_only_what_is_right_in_front_unless_projected() {
        let (close, ..) = throw_punch(1.0, 1, 0.9, false);
        assert!(close > 0.0, "missed a target right in front");
        let (far, ..) = throw_punch(1.0, 1, 2.0, false);
        assert_eq!(far, 0.0, "an average punch reached 2 m");
        let (strong, ..) = throw_punch(4.6, 1, 2.0, false);
        assert!(strong > 0.0, "an INT 100 punch didn't project to 2 m");
    }

    #[test]
    fn a_punch_knocks_a_small_round_crater() {
        let (_, crater, _) = throw_punch(1.0, 0, 0.7, true);
        assert!(!crater.is_empty(), "no crater");
        // Small and round, under where it landed.
        assert!(crater.iter().all(|p| p.xz().length() < 0.6), "crater spread too far: {crater:?}");
        assert!(crater.len() < 40, "crater too big: {} samples", crater.len());
        let (_, big, _) = throw_punch(4.6, 0, 0.7, true);
        assert!(big.len() > crater.len() * 4, "STR barely grew the crater: {} -> {}", crater.len(), big.len());
    }

    #[test]
    fn a_slash_ploughs_a_groove_where_the_dot_sweeps() {
        let groove = plough(2.0, 0.6);
        assert!(!groove.is_empty(), "nothing carved");
        // Out ahead, where the dot looked, never behind.
        assert!(groove.iter().all(|p| p.z < -0.5), "carved behind the eye");
        // Following the sweep across, not a single stamp.
        let (lo, hi) = groove.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
        assert!(hi - lo > 0.75, "groove only {:.2} m across", hi - lo);
        // Stronger cuts more; out of range cuts nothing.
        assert!(plough(3.0, 0.6).len() > groove.len());
        assert!(plough(1.0, 0.25).is_empty(), "cut beyond range");
    }

    #[test]
    fn a_strong_slash_cuts_what_is_right_in_front() {
        // Looking steeply down at ground closer than the sword's tip (as
        // with a trunk you stand against): it still cuts.
        assert!(!plough(4.6, 1.2).is_empty(), "nothing carved up close");
        assert!(!plough(1.0, 1.2).is_empty(), "nothing carved up close at average STR");
        // Swept across a trunk right in front: cut into it, at full width
        // (the swing is under way by the time it gets there).
        for carve in [1.0, 4.6] {
            let cut = plough_with(carve, 0.0, true).iter().filter(|p| p.y > -1.0).count();
            assert!(cut > 0, "STR carve {carve}: nothing cut from the trunk");
        }
    }

    #[test]
    fn a_slow_slash_cuts_less_than_a_brisk_one_and_a_crawl_cuts_nothing() {
        // The same sweep across a wall of soil, at the usual pace, at a
        // third of it, and at a crawl (a tenth).
        let at = |slow: usize| {
            let input = move |frame: usize| match frame {
                0..20 => (Vec2::new(-12.0, 0.0), false),
                f if f < 20 + 50 * slow => (Vec2::new(14.0 / slow as f32, 0.0), true),
                _ => (Vec2::ZERO, false),
            };
            swing_through(1.0, 0.0, false, Some(crate::palette::mat::SOIL), Grade::Steel, 70 + 50 * slow, input).len()
        };
        let (brisk, slow, crawl) = (at(1), at(3), at(10));
        assert!(brisk > 0 && slow * 2 < brisk && crawl == 0, "carved: brisk {brisk}, slow {slow}, crawl {crawl}");
        // And a faster swing does no more than a brisk one.
        let fast = swing_through(1.0, 0.0, false, Some(crate::palette::mat::SOIL), Grade::Steel, 120, |frame| match frame {
            0..20 => (Vec2::new(-12.0, 0.0), false),
            20..45 => (Vec2::new(28.0, 0.0), true),
            _ => (Vec2::ZERO, false),
        })
        .len();
        assert!(fast <= brisk * 5 / 4, "carved: fast {fast}, brisk {brisk}");
    }

    #[test]
    fn holding_the_grip_is_one_slash_not_a_stream() {
        // Grip once and sweep back and forth over the ground for 3 s: the
        // first sweep cuts; once it turns back (slowing through the turn),
        // the slash is spent.
        let held = swing_through(2.0, 0.6, false, None, Grade::Steel, 240, |frame| match frame {
            0..20 => (Vec2::new(-12.0, 0.0), false),
            f if f < 200 => (Vec2::new(if (f - 20) / 30 % 2 == 0 { 20.0 } else { -20.0 }, 0.0), true),
            _ => (Vec2::ZERO, false),
        })
        .len();
        let once = swing_through(2.0, 0.6, false, None, Grade::Steel, 120, |frame| match frame {
            0..20 => (Vec2::new(-12.0, 0.0), false),
            20..50 => (Vec2::new(20.0, 0.0), true),
            _ => (Vec2::ZERO, false),
        })
        .len();
        assert!(once > 0 && held <= once * 5 / 4, "carved: held and swept six times {held}, one sweep {once}");
    }

    #[test]
    fn a_wooden_sword_breaks_stone_that_fists_barely_mark() {
        use crate::palette::mat;
        // One slash across stone at average STR, with a branch.
        // One level slash into a stone wall at average STR, with a branch.
        let swing = |grade: Grade| {
            let mut n = 0.0;
            for pitch in [0.0, 0.3] {
                n += plough_graded(grade, pitch, Some(mat::STONE)).len() as f32 * mat::yield_of(mat::STONE) * 0.5;
            }
            n
        };
        let (slash, steel) = (swing(Grade::Wood), swing(Grade::Steel));
        // One full-power jab straight down at stone.
        let mut c = Combat::default();
        c.equip(WeaponKind::Fists);
        let jab = {
            use crate::generate::Flat;
            use crate::mesher::MeshSettings;
            let palette = crate::palette::Palette::default();
            let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: -0.7 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
            for z in -1..=0 {
                for y in -1..=0 {
                    for x in -1..=0 {
                        terrain.load_now(IVec3::new(x, y, z), &palette);
                    }
                }
            }
            terrain.sculpt(Shape::Box { center: Vec3::new(0.0, -0.7, 0.0), half: Vec3::splat(1.0), rotation: Quat::IDENTITY }, Brush::Paint(mat::STONE));
            terrain.carved.clear();
            let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)));
            for frame in 0..90 {
                let (mut hits, mut arrows) = (Vec::new(), Vec::new());
                let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
                c.step(WieldInput { lmb: frame < 60, ..default() }, 1.0 / 60.0, &view, &mut world);
            }
            terrain.carved.iter().map(|d| d.samples.len()).sum::<usize>() as f32 * mat::yield_of(mat::STONE)
        };
        assert!(slash >= 3.0 * jab.max(0.8) && steel > slash, "STR 10 on stone: a wooden-sword slash gathers {slash}, steel {steel}, a charged jab {jab}");
    }

    #[test]
    #[ignore]
    fn economy_census() {
        use crate::palette::mat;
        let jab_on = |m: crate::field::MaterialId| {
            use crate::generate::Flat;
            use crate::mesher::MeshSettings;
            let mut c = Combat::default();
            c.equip(WeaponKind::Fists);
            let palette = crate::palette::Palette::default();
            let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: -0.7 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
            for z in -1..=0 { for y in -1..=0 { for x in -1..=0 { terrain.load_now(IVec3::new(x, y, z), &palette); } } }
            terrain.sculpt(Shape::Box { center: Vec3::new(0.0, -0.7, 0.0), half: Vec3::splat(1.0), rotation: Quat::IDENTITY }, Brush::Paint(m));
            terrain.carved.clear();
            let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)));
            for frame in 0..90 {
                let (mut hits, mut arrows) = (Vec::new(), Vec::new());
                let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
                c.step(WieldInput { lmb: frame < 60, ..default() }, 1.0 / 60.0, &view, &mut world);
            }
            terrain.carved.iter().map(|d| d.samples.len()).sum::<usize>() as f32
        };
        for (name, m) in [("leaves", mat::LEAVES[0]), ("bark", mat::BARK), ("soil", mat::SOIL), ("stone", mat::STONE)] {
            let slash = |g: Grade| [0.0, 0.3].iter().map(|&p| plough_graded(g, p, Some(m)).len() as f32 * 0.5).sum::<f32>();
            let per = |n: f32| 16.0 / (n * mat::yield_of(m)).max(1e-3);
            eprintln!("{name}: blows per 1 m block at STR 10: charged jab {:.1}, wooden slash {:.1}, steel slash {:.1}", per(jab_on(m)), per(slash(Grade::Wood)), per(slash(Grade::Steel)));
        }
    }

    #[test]
    fn idle_sword_points_toward_the_dot() {
        assert_eq!(idle_sword_dir(Vec2::ZERO), Vec3::NEG_Z);
        // Dot at the idle rim, up: blade straight up (90° off forward).
        let up = idle_sword_dir(Vec2::new(0.0, HAND_MAX_RADIUS));
        assert!(up.y > 0.99, "{up}");
        // Halfway out to the right: 45° right of forward.
        let right = idle_sword_dir(Vec2::new(HAND_MAX_RADIUS * 0.5, 0.0));
        assert!((right.x - right.z.abs()).abs() < 1e-3 && right.x > 0.0, "{right}");
    }

    #[test]
    fn spear_tip_lands_on_the_crosshair_line() {
        for off in [Vec2::ZERO, Vec2::new(0.03, -0.02)] {
            let (_, _, hand) = arm_positions(0.0, off);
            let tip = hand + spear_tip_dir(off) * SPEAR_LENGTH;
            assert!(tip.x.abs() < 1e-4 && tip.y.abs() < 1e-4, "tip {tip} off the view axis");
        }
    }

    #[test]
    fn technique_needs_a_full_swing_through_the_circle() {
        let mut h = VecDeque::new();
        // Swing from far left, through the center, to the right in 0.2 s.
        for i in 0..=20 {
            let t = i as f32 * 0.01;
            h.push_back((t, Vec2::new(-0.4 + 0.04 * i as f32, 0.0)));
        }
        assert!(technique(&h, 0.2), "a full swing crossing the center qualifies");
        // A small wiggle near the center doesn't.
        let small: VecDeque<_> = (0..=20).map(|i| (i as f32 * 0.01, Vec2::new(0.05 * ((i % 2) as f32), 0.0))).collect();
        assert!(!technique(&small, 0.2));
    }

    #[test]
    fn bow_draw_follows_the_dragged_hand() {
        assert_eq!(bow_charge(Vec2::ZERO), 0.0);
        assert_eq!(bow_charge(Vec2::new(0.0, BOW_CHARGE_RADIUS)), 1.0);
        let half = bow_charge(Vec2::new((BOW_IDLE_RADIUS + BOW_CHARGE_RADIUS) * 0.5, 0.0));
        assert!((half - 0.5).abs() < 1e-4);
    }

    #[test]
    fn knockback_never_pulls_the_target_toward_the_attacker() {
        let hit = |dir: Vec3| CombatHit {
            target: Entity::PLACEHOLDER,
            dir,
            point: Vec3::new(0.0, 0.5, -2.0),
            from: Vec3::new(0.0, 1.6, 0.0),
            damage: 0.0,
            crit: false,
            technique: false,
            by: None,
        };
        assert!(hit(Vec3::new(0.0, -0.7, 0.7).normalize()).push_dir().z < -0.9);
        let p = hit(Vec3::X).push_dir();
        assert!(p.z < 0.0 && p.x > 0.5);
    }

    fn body(feet: Vec3, radius: f32, height: f32) -> Target {
        Target { entity: Entity::PLACEHOLDER, feet, hittable: Hittable { radius, height } }
    }

    #[test]
    fn a_slash_meets_the_whole_body_not_just_its_middle() {
        let eye = Vec3::new(0.0, 1.65, 0.0);
        let man = body(Vec3::new(0.0, 0.0, -2.0), 0.3, 1.8);
        // Level at head height: the middle is 0.88 m below, but it's the body.
        assert!(force_meets(&man, eye, eye + Vec3::NEG_Z * 3.0, 0.25).is_some());
        // Over the top of his head: a miss.
        let high = Vec3::new(0.0, 2.5, 0.0);
        assert!(force_meets(&man, high, high + Vec3::NEG_Z * 3.0, 0.25).is_none());
    }

    #[test]
    fn a_small_slime_is_hit_by_a_slash_at_its_feet_not_one_over_it() {
        let eye = Vec3::new(0.0, 1.65, 0.0);
        let slime = body(Vec3::new(0.0, 0.0, -1.8), 0.42 * 0.5, 0.7 * 0.5);
        // A level slash flies well over it.
        assert!(force_meets(&slime, eye, eye + Vec3::NEG_Z * 2.0, 0.25).is_none());
        // Swung down into the ground where it sits: hit, near the ground.
        let at = force_meets(&slime, eye, Vec3::new(0.0, 0.0, -1.9), 0.25).expect("hit");
        assert!(at.y < 0.4, "met it low ({at})");
        // Into the ground a little short of it still catches it (its radius + the margin).
        assert!(force_meets(&slime, eye, Vec3::new(0.0, 0.0, -1.5), 0.25).is_some());
        assert!(force_meets(&slime, eye, Vec3::new(0.0, 0.0, -0.9), 0.25).is_none());
    }
}
