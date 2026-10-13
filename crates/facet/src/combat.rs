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
//!   once per grip. Release eases it back to idle. A full-length swing that
//!   connects as the hand crosses the inner circle is a technique crit
//!   (×1.5; the ring turns green when it's set up).
//! - **Spear.** Hold LMB and drag the dot outward: the spear pulls back with
//!   it. Release outside the center dot to thrust (the dot snaps back to the
//!   center as the spear drives forward); inside, the attack is cancelled.
//!   Holding through recovery charges again.
//! - **Fists.** LMB is the left fist, RMB the right; each works like the
//!   spear. Hold to wind it back (longer, or dragging the dot out, winds
//!   further), release to punch at the crosshair: a tap is a quick jab, a
//!   full wind-up hits hardest. The reach is short (`FIST_REACH`: you have
//!   to be right in front of the target) unless STR projects it, and what
//!   it meets in terrain gets a small round crater.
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
//!   full strength out to `Combat::reach` (longer with STR), then weakens
//!   to nothing over `Combat::fade`. Where the ray meets terrain it ploughs
//!   a groove (`Stroke`) that follows the dot as you swing: narrow at the
//!   start, swelling to its full STR width, as deep as the strength there,
//!   and running on a little past the end of the swing to a point. What
//!   the ray sweeps across is hit, weaker with distance. Both land once the
//!   force has flown that far (`WAVE_SPEED`). A ring (`aim_marker`) shows
//!   where the ray meets a surface in range.

use std::collections::VecDeque;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::human::HumanAssets;
use crate::lowpoly::{MeshBuilder, Rng};
use crate::debris::Streak;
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
const SWORD_LENGTH: f32 = 1.0;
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
/// How far a punch reaches from the eye (m) at average STR: right up to
/// the target. STR projects it like a slash (`Combat::reach`).
const FIST_REACH: f32 = 0.9;
/// How far the fist itself travels out from the eye.
const FIST_EXTEND: f32 = 0.62;
/// Holding this long winds a fist all the way back.
const FIST_WIND_TIME: f32 = 0.35;
const FIST_THRUST_TIME: f32 = 0.09;
const FIST_LINGER_TIME: f32 = 0.05;
const FIST_RECOVER_TIME: f32 = 0.16;
/// A punch lands once the fist is this far out.
const FIST_CONTACT: f32 = 0.7;
/// Damage of a fully wound punch, relative to a sword blow; a tap jab
/// does `FIST_JAB` of that.
const FIST_DAMAGE: f32 = 0.6;
const FIST_JAB: f32 = 0.45;
/// Reach around the punch's line (beyond the target's own radius).
const FIST_HIT_MARGIN: f32 = 0.15;
/// A punch's crater radius (m) at full strength and average STR.
const FIST_CRATER: f32 = 0.3;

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

/// One fist: the same stages as a spear thrust.
#[derive(Clone, Copy, Debug)]
pub struct Fist {
    pub phase: StabPhase,
    /// Where it is: 0 = guard, 1 = fully out, below 0 = wound back.
    pub out: f32,
    /// Its button, last frame.
    held: bool,
    /// Seconds wound so far, and how far back (0..1).
    winding: f32,
    wind: f32,
    /// Thrust / recovery progress, or linger time left.
    timer: f32,
    /// `out` when the thrust or recovery began.
    from: f32,
    /// This punch's strength (a jab .. a full wind-up).
    power: f32,
    struck: bool,
}

impl Default for Fist {
    fn default() -> Self {
        Self { phase: StabPhase::Idle, out: 0.0, held: false, winding: 0.0, wind: 0.0, timer: 0.0, from: 0.0, power: 0.0, struck: false }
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
    /// The (projected) blade this frame and last, world (hand, tip), while
    /// a slash is gripped: what effects draw the slash along.
    pub swept: Option<(Vec3, Vec3)>,
    pub prev_swept: Option<(Vec3, Vec3)>,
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
    lmb_prev: bool,
    /// Left and right fists.
    pub fists: [Fist; 2],
    rng: Rng,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            enabled: false,
            weapon: WeaponKind::Sword,
            power: 1.0,
            carve: 1.0,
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
            swept: None,
            prev_swept: None,
            dot_scale: DOT_SCALE,
            stroke: Stroke::default(),
            turned: 0.0,
            prev_aim: None,
            in_flight: Vec::new(),
            lmb_prev: false,
            fists: [Fist::default(); 2],
            rng: Rng(0x9e37_79b9),
        }
    }
}

impl Combat {
    /// Switch weapons (resets every weapon's state).
    pub fn equip(&mut self, weapon: WeaponKind) {
        *self = Self { enabled: self.enabled, weapon, elbow_angle: self.elbow_angle, script: self.script, ..default() };
    }

    /// Is the weapon in use (gripped / charging / drawing)? The camera slows.
    /// How far a slash reaches (m): the blade, projected further by STR
    /// (`carve`), so a strong slash lands where its big mark is.
    /// (Fists: a punch's reach from the eye.)
    pub fn reach(&self) -> f32 {
        let base = if self.weapon == WeaponKind::Fists { FIST_REACH } else { SWORD_LENGTH };
        base * self.carve.max(1.0)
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
        (1.0 - (d - self.reach()).max(0.0) / self.fade()).clamp(0.0, 1.0)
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

    /// The groove's full half-width (STR).
    fn groove_half_width(&self) -> f32 {
        GROOVE_HALF_WIDTH * self.carve.max(1.0)
    }

    /// Send something out with the slash's force: it lands once the force
    /// has flown from the steel's tip to `d` m out.
    fn launch(&mut self, d: f32, landing: Landing) {
        let steel = if self.weapon == WeaponKind::Fists { FIST_EXTEND } else { SWORD_LENGTH };
        self.in_flight.push(((d - steel).max(0.0) / WAVE_SPEED, landing));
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
        if let Some(a) = prev {
            if t >= cutoff {
                let seg = p - a;
                let u = if seg.length_squared() > 0.0 { (-a.dot(seg) / seg.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
                best = best.min((a + seg * u).length()).min(p.length());
            }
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
pub fn fist_pose(c: &Combat, i: usize) -> Vec3 {
    let side = if i == 0 { -1.0 } else { 1.0 };
    let guard = Vec3::new(0.19 * side, -0.22, -0.36);
    let wound = Vec3::new(0.04 * side, -0.03, 0.1);
    let strike = Vec3::new(0.04 * side, -0.08, -FIST_EXTEND);
    let out = c.fists[i].out;
    if out < 0.0 { guard + wound * -out } else { guard.lerp(strike, out) }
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
            .add_systems(PostUpdate, slash_trails);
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
        commands.insert_resource(ViewAssets { arrow: meshes.add(arrow_mesh()), material: assets.material.clone() });
    }
}

fn cursor_locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

// ── The weapon state machines ──────────────────────────────────────────────

/// Snapshot every `Hittable` (except the player) for this frame's strikes.
pub fn snapshot_targets(targets: &Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>) -> Vec<Target> {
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
    mut players: Query<(&mut FirstPerson, &Transform)>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>,
    view: Option<Res<ViewAssets>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let _t = crate::profile::scope("combat: update_combat");
    let Ok((fp, feet)) = players.single() else { return };
    // Wield from the eye (the first-person camera; in third person the
    // camera is elsewhere but the weapon is still held from the eye).
    let cam = &fp.eye(feet);
    let dt = time.delta_secs().min(0.05);
    let c = &mut *combat;
    if let Ok((mut fp, _)) = players.single_mut() {
        fp.look_scale = if c.enabled && c.engaged() { ENGAGED_LOOK_SCALE } else { 1.0 };
    }
    if !c.enabled {
        c.lmb_prev = false;
        return;
    }
    let live = cursor_locked(&cursors);
    let (mouse_px, lmb, rmb) = match c.script {
        Some(s) => (s.mouse, s.lmb, s.rmb),
        None if live => (motion.delta, mouse.pressed(MouseButton::Left), mouse.pressed(MouseButton::Right)),
        None => (Vec2::ZERO, false, false),
    };
    let strafe = keys.pressed(KeyCode::KeyD) as i32 as f32 - keys.pressed(KeyCode::KeyA) as i32 as f32;
    let snapshot = snapshot_targets(&targets);
    let (mut out_hits, mut arrows) = (Vec::new(), Vec::new());
    let mut world = Strikes { terrain: &mut terrain, targets: &snapshot, owner: None, hits: &mut out_hits, arrows: &mut arrows };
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
        self.prev_swept = self.swept.take();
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
                    sword_strike(c, world, view);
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
                            let speed = ARROW_SPEED_MIN + (ARROW_SPEED_MAX - ARROW_SPEED_MIN) * c.charge;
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

/// Both fists, each on its own button: press to wind back (further the
/// longer it's held or the further the dot is dragged out), release to
/// punch, then a moment out and back to the guard. Pressing again while it
/// comes back winds the next one at once.
fn fists_step(c: &mut Combat, held: [bool; 2], dt: f32, world: &mut Strikes, view: &GlobalTransform) {
    let ease = |t: f32| 1.0 - (1.0 - t) * (1.0 - t);
    let drag = ((c.hand_offset.length() - SPEAR_IDLE_RADIUS) / (SPEAR_CHARGE_RADIUS - SPEAR_IDLE_RADIUS)).clamp(0.0, 1.0);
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
                f.wind = (f.winding / FIST_WIND_TIME).max(drag).min(1.0);
                f.out += (-f.wind - f.out) * (1.0 - (-20.0 * dt).exp());
                if !down {
                    f.phase = StabPhase::Thrusting;
                    f.timer = 0.0;
                    f.from = f.out;
                    f.power = FIST_JAB + (1.0 - FIST_JAB) * f.wind;
                    f.struck = false;
                }
            }
            StabPhase::Thrusting => {
                f.timer += dt / FIST_THRUST_TIME;
                f.out = f.from + (1.0 - f.from) * ease(f.timer.min(1.0));
                if !f.struck && f.out >= FIST_CONTACT {
                    f.struck = true;
                    punches.push(f.power);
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
    // A punch in flight throws its force on ahead (the slash trail).
    let (eye, aim) = (view.translation(), view.rotation() * Vec3::NEG_Z);
    let range = c.range();
    if let Some(i) = (0..2).find(|&i| c.fists[i].phase == StabPhase::Thrusting) {
        let fist = view.transform_point(fist_pose(c, i));
        let end = world.terrain.raycast(eye, aim, range).map_or(eye + aim * range, |h| h.point);
        c.swept = Some((fist, end));
    }
    for power in punches {
        punch(c, power, world, view);
    }
}

/// A punch lands: along the crosshair line out to the (STR-projected)
/// reach, it hits what it meets, weaker with distance, and knocks a small
/// round crater into terrain.
fn punch(c: &mut Combat, power: f32, world: &mut Strikes, view: &GlobalTransform) {
    let (eye, aim) = (view.translation(), view.rotation() * Vec3::NEG_Z);
    let range = c.range();
    let margin = FIST_HIT_MARGIN * c.carve.max(1.0).sqrt();
    for t in world.targets {
        let (e, h) = (t.entity, t.hittable);
        if world.owner == Some(e) {
            continue;
        }
        let center = h.center(t.feet);
        let along = (center - eye).dot(aim);
        let (off, _) = crate::query::segment_distance(eye, eye + aim * range, center, center);
        if along <= 0.0 || off >= h.radius + margin {
            continue;
        }
        // How far the punch carries to reach it (its near side).
        let d = (along - h.radius).max(0.0);
        let strength = c.strength_at(d);
        if strength < MIN_STRENGTH {
            continue;
        }
        let crit = c.roll_crit();
        let damage = BASE_ATTACK * FIST_DAMAGE * power * c.power * strength * if crit { 2.0 } else { 1.0 };
        let hit = CombatHit { target: e, dir: aim, point: center, from: eye, damage, crit, technique: power >= 0.99 };
        c.launch(d, Landing::Hit(hit));
    }
    if let Some(hit) = world.terrain.raycast(eye, aim, range) {
        let strength = c.strength_at(hit.distance);
        let radius = FIST_CRATER * c.carve.max(1.0) * strength * (0.6 + 0.4 * power);
        if strength >= MIN_STRENGTH {
            let crater = Shape::Sphere { center: hit.point + aim * radius * 0.35, radius };
            c.launch(hit.distance, Landing::Cut(crater));
        }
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
fn sword_strike(c: &mut Combat, world: &mut Strikes, view: &GlobalTransform) {
    let cam_pos = view.translation();
    let (hand_w, blade) = c.blade_line(view);
    let tip = hand_w + blade * SWORD_LENGTH;
    let tip_motion = c.prev_tip.map_or(Vec3::ZERO, |p| tip - p);
    c.prev_tip = Some(tip);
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
    let margin = BLADE_HIT_MARGIN * c.carve.max(1.0).sqrt();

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
        let swept = (0..=3).any(|k| {
            let to = prev_end.map_or(end, |p| p.lerp(end, k as f32 / 3.0));
            crate::query::segment_distance(eye, to, center, center).0 < h.radius + margin
        });
        if !steel && !swept {
            continue;
        }
        let d = if steel { 0.0 } else { ((center - eye).dot(aim) - behind).max(0.0) };
        let strength = c.strength_at(d);
        if strength < MIN_STRENGTH {
            continue;
        }
        c.hit.push(e);
        let crit = c.roll_crit();
        let damage = BASE_ATTACK * c.power * strength * if crit { 2.0 } else { 1.0 } * if technique_crit { 1.5 } else { 1.0 };
        let hit = CombatHit { target: e, dir: tip_motion.normalize_or_zero(), point: center, from: cam_pos, damage, crit, technique: technique_crit };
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
    let strength = c.strength_at(d);
    let full = c.groove_half_width();
    if strength < MIN_STRENGTH {
        c.finish_stroke(world.terrain);
        return;
    }
    // Jumped to another surface (a wall behind a ledge): start afresh.
    if c.stroke.last.is_some_and(|l| l.at.distance(hit.point) > full * 6.0 + 1.0) {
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

/// Send every gripped slash's force flying: motes from the steel's tip out
/// along the aim ray to where it meets a surface (or dies away at range).
/// Bigger with STR.
fn slash_trails(time: Res<Time>, combat: Res<Combat>, armed: Query<&crate::armed::Armed, Without<crate::human::PlayerBody>>, mut streaks: MessageWriter<Streak>) {
    let _t = crate::profile::scope("combat: slash_trails");
    let dt = time.delta_secs().max(1e-4);
    for c in std::iter::once(&*combat).chain(armed.iter().map(|a| &a.combat)) {
        let (Some((tip1, end1)), Some((tip0, end0))) = (c.swept, c.prev_swept) else { continue };
        let carve = c.carve.max(1.0);
        // Only a moving slash throws its force.
        let speed = (tip1.distance(tip0) / dt).max(end1.distance(end0) / dt);
        if speed < 2.0 {
            continue;
        }
        let length = tip1.distance(end1);
        let spacing = 0.06 + 0.06 * carve;
        let along = (length / spacing).ceil().clamp(1.0, 60.0) as usize;
        let points = (0..along)
            .map(|i| {
                let s = (i as f32 + 0.5) / along as f32;
                let at = tip0.lerp(end0, s).lerp(tip1.lerp(end1, s), 0.5);
                (at, (length * (1.0 - s) + 0.1) / WAVE_SPEED)
            })
            .collect();
        let out = (end1 - tip1).normalize_or_zero();
        let fade = (c.fade() / WAVE_SPEED).min(0.5 * (length + 0.1) / WAVE_SPEED);
        // Faint sparks at average STR; a broad wave when strong.
        streaks.write(Streak { points, velocity: out * WAVE_SPEED, fade, size: 0.015 + 0.022 * (carve - 1.0) });
    }
}

/// Where a slash would plough: a ring where the aim ray meets a surface
/// within range, the groove's full width, fainter as the force weakens.
fn aim_marker(combat: Res<Combat>, terrain: Res<Terrain>, players: Query<(&FirstPerson, &Transform)>, mut gizmos: Gizmos) {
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
    let Some(hit) = terrain.raycast(eye, aim, behind + c.range()) else { return };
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
    let tip = hand_w + dir * spec.length;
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
            world.hits.push(CombatHit { target: e, dir, point: h.center(t.feet), from: cam_pos, damage: BASE_ATTACK * mult * c.power, crit: crit || technique, technique });
        }
    }
    if !c.struck_terrain {
        if let Some(hit) = world.terrain.raycast(hand_w, dir, spec.length) {
            world.terrain.sculpt(Shape::Sphere { center: hit.point - hit.normal * 0.04, radius: 0.15 * c.carve }, Brush::Remove);
            c.struck_terrain = true;
        }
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

fn pose_viewmodel(combat: Res<Combat>, bodies: Query<(), With<crate::human::PlayerBody>>, mut parts: Query<(&ViewPart, &mut Transform, &mut Visibility)>) {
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

    for (part, mut tf, mut vis) in &mut parts {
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
    targets: Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>,
    players: Query<&GlobalTransform, With<FirstPerson>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs().min(0.05);
    let shooter = players.single().map(|t| t.translation()).unwrap_or_default();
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
                hits.write(CombatHit { target: t, dir: a.vel.normalize_or_zero(), point: center, from: shooter, damage: a.damage, crit: false, technique: a.full });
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
            terrain.sculpt(post, Brush::Add(crate::palette::mat::STONE));
            terrain.carved.clear();
        }
        let mut c = Combat { enabled: true, carve, ..default() };
        let (dt, mut yaw) = (1.0 / 60.0, 0.0f32);
        let look = 0.0022 * ENGAGED_LOOK_SCALE;
        for frame in 0..120 {
            let (mouse, lmb) = match frame {
                0..20 => (Vec2::new(-12.0, 0.0), false),
                20..70 => (Vec2::new(14.0, 0.0), true),
                _ => (Vec2::ZERO, false),
            };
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

    /// Throw one fully wound punch with `button` (0 left, 1 right) at a
    /// target `dist` m ahead (its center at eye height) or, with `ground`,
    /// straight down at flat ground that far below the eye. Returns the
    /// damage dealt, everything carved away, and how far out each fist got.
    fn throw_punch(carve: f32, button: usize, dist: f32, ground: bool) -> (f32, Vec<Vec3>, [f32; 2]) {
        use crate::generate::Flat;
        use crate::mesher::MeshSettings;
        let palette = crate::palette::Palette::default();
        let floor = if ground { -dist } else { -30.0 };
        let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: floor }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        let hittable = Hittable { radius: 0.3, height: 1.8 };
        let target = Target { entity: World::new().spawn_empty().id(), feet: Vec3::new(0.0, -hittable.height * 0.43, -dist), hittable };
        let targets = if ground { vec![] } else { vec![target] };
        let pitch = if ground { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
        let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(pitch)));
        let mut c = Combat { enabled: true, carve, ..default() };
        c.equip(WeaponKind::Fists);
        c.carve = carve;
        let (mut damage, mut furthest) = (0.0, [0.0f32; 2]);
        for frame in 0..60 {
            let held = frame < 25;
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &targets, owner: None, hits: &mut hits, arrows: &mut arrows };
            c.step(WieldInput { lmb: held && button == 0, rmb: held && button == 1, ..default() }, 1.0 / 60.0, &view, &mut world);
            damage += hits.iter().map(|h| h.damage).sum::<f32>();
            for i in 0..2 {
                furthest[i] = furthest[i].max(c.fists[i].out);
            }
        }
        (damage, terrain.carved.iter().flat_map(|d| d.samples.iter().map(|(p, _)| *p)).collect(), furthest)
    }

    #[test]
    fn each_button_throws_its_own_fist() {
        let (_, _, out) = throw_punch(1.0, 1, 1.0, false);
        assert!(out[1] > 0.95 && out[0] == 0.0, "RMB: {out:?}");
        let (_, _, out) = throw_punch(1.0, 0, 1.0, false);
        assert!(out[0] > 0.95 && out[1] == 0.0, "LMB: {out:?}");
    }

    #[test]
    fn a_punch_reaches_only_what_is_right_in_front_unless_strong() {
        let (close, ..) = throw_punch(1.0, 1, 0.9, false);
        assert!(close > 0.0, "missed a target right in front");
        let (far, ..) = throw_punch(1.0, 1, 2.0, false);
        assert_eq!(far, 0.0, "an average punch reached 2 m");
        let (strong, ..) = throw_punch(4.6, 1, 2.0, false);
        assert!(strong > 0.0, "a STR 100 punch didn't project to 2 m");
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
        };
        assert!(hit(Vec3::new(0.0, -0.7, 0.7).normalize()).push_dir().z < -0.9);
        let p = hit(Vec3::X).push_dir();
        assert!(p.z < 0.0 && p.x > 0.5);
    }
}
