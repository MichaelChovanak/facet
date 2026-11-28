//! Armed humans: each carries its own [`Combat`] and drives it with the same
//! [`WieldInput`] a player gives (mouse motion + LMB), produced by a small
//! brain instead of a mouse. The weapon state machine, hit tests and terrain
//! strikes are the player's code, stepped from the human's eye frame, so a
//! villager's swing is the exact motion the player would make.
//!
//! The body side (the right arm reaching the hand, the held weapon) is posed
//! in `human::pose_armed` from [`weapon_pose`](crate::combat::weapon_pose).

use bevy::prelude::*;

use crate::combat::{Combat, CombatHit, Foe, HAND_SENSITIVITY, Hittable, Strikes, Target, WeaponKind, WieldInput, snapshot_targets};
use crate::creature::Creature;
use crate::dungeon::{Core, Mob};
use crate::human::{EYE, Flee};
use crate::lowpoly::Rng;
use crate::player::FirstPerson;
use crate::terrain::Terrain;

/// A human carrying a weapon.
#[derive(Component)]
pub struct Armed {
    pub combat: Combat,
    /// Aim pitch of the eye frame (rad, + up).
    pub pitch: f32,
    /// The held weapon's mesh entity (child of the human's root).
    pub visual: Entity,
    /// Practice mode: ignore foes' distance and loop through every strike in
    /// the library at a forward, upward and downward aim (the spar demo).
    pub drill: bool,
    /// How far into a fighting stance (0 standing .. 1 fighting), eased.
    pub fight: f32,
    /// The eye the weapon is posed from (model space): `EYE`, or for the
    /// player's body, wherever the camera really is.
    pub eye: Vec3,
    /// Where to head when no foe is near (a raider's: the Core).
    pub goal: Option<Vec3>,
    /// A wall in the way, to cut through (struck like a foe standing there).
    pub breach: Option<Vec3>,
    /// Fights the player too (a raider), not only `Foe`s.
    pub hostile: bool,
    brain: Brain,
}

impl Armed {
    pub fn new(weapon: WeaponKind, visual: Entity, seed: u32) -> Self {
        let mut combat = Combat::default();
        combat.equip(weapon);
        combat.enabled = true;
        Self { combat, pitch: 0.0, visual, drill: false, fight: 0.0, eye: EYE, goal: None, breach: None, hostile: false, brain: Brain { plan: Plan::Rest, reps: 0, rng: Rng(seed.wrapping_mul(747_796_405) | 1) } }
    }

    /// Start the drill at the library strike named `name` (if any).
    pub fn drill_from(&mut self, name: &str) {
        if let Some(i) = library(self.combat.weapon).iter().position(|s| s.name == name) {
            self.brain.reps = i;
        }
    }

    /// The step under way, if any, for the legs: (foot index, where it lands
    /// relative to its stance spot (m, body frame), seconds left). It lands
    /// half the body's step past its spot, so the stance opens up the way
    /// it moved and the planted foot is left half a step behind.
    pub fn footstep(&self) -> Option<(usize, Vec2, f32)> {
        match self.brain.plan {
            Plan::Play { strike, key, t, .. } if key == strike.step.key && t < strike.step.time => {
                Some((strike.step.foot.index(), strike.step.by * 0.5, strike.step.time - t))
            }
            _ => None,
        }
    }

    /// The eye frame (world) the weapon is wielded from: the head's eye
    /// position, facing the body's heading, tilted by `pitch`.
    pub fn view(&self, root: &Transform) -> GlobalTransform {
        GlobalTransform::from(Transform { translation: root.transform_point(EYE), rotation: root.rotation * Quat::from_rotation_x(self.pitch), scale: Vec3::ONE })
    }
}

/// One step of a pre-designed strike: move the dot (the hand offset, as a
/// player's mouse would) to `dot` over `moving` seconds (negative: at
/// `TRAVEL_SPEED`, timed by distance) with LMB `lmb` and RMB `rmb` (only
/// fists use it), then hold it there for `hold` seconds.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub dot: Vec2,
    pub lmb: bool,
    pub rmb: bool,
    pub moving: f32,
    pub hold: f32,
}

const fn key(x: f32, y: f32, lmb: bool, moving: f32, hold: f32) -> Key {
    Key { dot: Vec2::new(x, y), lmb, rmb: false, moving, hold }
}

/// A travel key: move (LMB up) to a strike's start at `TRAVEL_SPEED`, so the
/// time depends on how far the hand has to go (`moving` < 0 means "by
/// distance").
const fn travel(x: f32, y: f32, hold: f32) -> Key {
    Key { dot: Vec2::new(x, y), lmb: false, rmb: false, moving: -1.0, hold }
}

/// Extra pause at a strike's starting point before it fires, so each swing
/// is easy to read (on top of the travel's own settle).
pub const WIND_PAUSE: f32 = 0.1;

/// How fast a slash sweeps the dot (about 0.71 across in 0.26 s).
const SWEEP_SPEED: f32 = 0.71 / 0.26;
/// Moving between strikes: a little slower than the cuts themselves.
pub const TRAVEL_SPEED: f32 = SWEEP_SPEED * 0.8;

impl Key {
    /// Seconds to move to this key's dot starting from `from`.
    fn moving_time(&self, from: Vec2) -> f32 {
        if self.moving >= 0.0 { self.moving } else { (from.distance(self.dot) / TRAVEL_SPEED).max(0.06) }
    }
}

/// A pre-designed strike: input keyframes played through the shared weapon
/// system. Everything is in the eye frame, so the same strike tilts with the
/// aim (a level slash becomes a rising or falling one looking up or down).
#[derive(Clone, Copy, Debug)]
pub struct StrikeDef {
    pub name: &'static str,
    pub keys: &'static [Key],
    /// The footwork that goes with it.
    pub step: Step,
}

/// A step taken with a strike, following the cut (one foot steps, generally
/// the one on the side the cut travels toward; the right when it's
/// straight ahead): `by` (m, x = right,
/// y = forward, in the body's frame) over the first `time` seconds of key
/// `key`, accelerating and settling like the hand. A cut across steps the
/// way the blade travels: left to right steps right, a chop down steps in,
/// a rising cut steps out.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub key: usize,
    /// The foot that steps (the other stays planted).
    pub foot: Foot,
    pub by: Vec2,
    pub time: f32,
}

/// Which foot takes a strike's step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foot {
    Left,
    Right,
}

impl Foot {
    /// Index into a human's legs (left, right).
    pub fn index(self) -> usize {
        self as usize
    }
}

const fn step(key: usize, foot: Foot, right: f32, forward: f32, time: f32) -> Step {
    Step { key, foot, by: Vec2::new(right, forward), time }
}

impl Step {
    /// Body velocity (m/s, body frame) `t` seconds into key `key`.
    fn velocity(&self, key: usize, t: f32) -> Vec2 {
        if key != self.key || t >= self.time || self.time <= 0.0 {
            return Vec2::ZERO;
        }
        // The derivative of the smoothstep the hand eases with.
        let u = t / self.time;
        self.by * (6.0 * u * (1.0 - u) / self.time)
    }
}

/// A slash: draw the hand to `ready` (the blade points that way), grip,
/// sweep the hand through the center out to `end` (the blade, rigid in the
/// grip, cuts through the front along that line), release. Strikes end where
/// they release: the brain flows into the next strike's ready position from
/// there, and only returns to guard when nothing follows.
macro_rules! slash {
    ($name:expr, ready: ($rx:expr, $ry:expr), end: ($ex:expr, $ey:expr), step: ($foot:ident, $sx:expr, $sy:expr)) => {
        StrikeDef {
            name: $name,
            // Step with the cut (and its follow-through).
            step: step(1, Foot::$foot, $sx, $sy, 0.32),
            keys: &[
                // Ready: travel to the starting side.
                travel($rx, $ry, 0.12 + WIND_PAUSE),
                // Slash: grip and sweep across.
                key($ex, $ey, true, 0.26, 0.06),
                // Release where it ends.
                key($ex, $ey, false, 0.0, 0.08),
            ],
        }
    };
}

/// Horizontal slash, left to right: the blade sweeps level through the front.
pub const HORIZONTAL_SLASH: StrikeDef = slash!("horizontal slash", ready: (-0.21, 0.0), end: (0.5, 0.0), step: (Right, S, 0.0));
/// Overhead: the blade raised straight up, chopped down through the front.
pub const OVERHEAD_SLASH: StrikeDef = slash!("overhead", ready: (0.0, 0.21), end: (0.0, -0.5), step: (Right, 0.0, S));
/// 45° cuts: from up-left down to the right, up-right down to the left, and
/// their rising reversals.
const D: f32 = 0.15; // ready: 0.21 out along the diagonal
const E: f32 = 0.35; // end: 0.5 out along the diagonal
/// Footwork: a step this long (m) with each cut, diagonal for the diagonals.
const S: f32 = 0.35;
const SD: f32 = S * std::f32::consts::FRAC_1_SQRT_2;
pub const DIAGONAL_TL_BR: StrikeDef = slash!("diagonal, top left to bottom right", ready: (-D, D), end: (E, -E), step: (Right, SD, SD));
pub const DIAGONAL_TR_BL: StrikeDef = slash!("diagonal, top right to bottom left", ready: (D, D), end: (-E, -E), step: (Left, -SD, SD));
pub const DIAGONAL_BR_TL: StrikeDef = slash!("rising diagonal, bottom right to top left", ready: (D, -D), end: (-E, E), step: (Left, -SD, -SD));
pub const DIAGONAL_BL_TR: StrikeDef = slash!("rising diagonal, bottom left to top right", ready: (-D, -D), end: (E, E), step: (Right, SD, -SD));

/// The sword strikes the brain knows (the drill cycles through all of them).
pub const SWORD_STRIKES: &[StrikeDef] =
    &[HORIZONTAL_SLASH, OVERHEAD_SLASH, DIAGONAL_TL_BR, DIAGONAL_TR_BL, DIAGONAL_BR_TL, DIAGONAL_BL_TR];

/// Spear thrust: hold LMB and drag the hand down and back to pull the spear
/// back, then release (the thrust itself is automatic).
pub const SPEAR_THRUST: StrikeDef = StrikeDef { name: "spear thrust", step: step(1, Foot::Right, 0.0, 0.4, 0.3), keys: &[key(0.06, -0.4, true, 0.3, 0.1), key(0.0, 0.0, false, 0.05, 0.5)] };

/// A fist's button held (`Foot::Left`: LMB, `Foot::Right`: RMB) while the dot
/// moves to (x, y): it charges, and where the dot ends up picks the punch.
const fn charge(fist: Foot, x: f32, y: f32, moving: f32, hold: f32) -> Key {
    Key { dot: Vec2::new(x, y), lmb: matches!(fist, Foot::Left), rmb: matches!(fist, Foot::Right), moving, hold }
}

/// Let go (the punch flies) and bring the dot home.
const fn let_go(hold: f32) -> Key {
    key(0.0, 0.0, false, 0.08, hold)
}

/// How far out a hook drags the dot (well past the ring, `HAND_MAX_RADIUS`).
const OUT: f32 = 0.38;

/// A punch: charge `fist` with the dot at (x, y) for `hold` s, let go, and
/// step (`foot`, right, forward) with it.
macro_rules! punch {
    ($name:expr, $fist:ident, ($x:expr, $y:expr), hold: $hold:expr, step: ($foot:ident, $sx:expr, $sy:expr)) => {
        StrikeDef { name: $name, step: step(1, Foot::$foot, $sx, $sy, 0.2), keys: &[charge(Foot::$fist, $x, $y, 0.14, $hold), let_go(0.3)] }
    };
}

/// Jabs: straight out (dot centered), stepping in.
pub const JAB_LEFT: StrikeDef = punch!("left jab", Left, (0.0, 0.0), hold: 0.2, step: (Left, 0.0, 0.25));
pub const JAB_RIGHT: StrikeDef = punch!("right jab", Right, (0.0, 0.0), hold: 0.35, step: (Right, 0.0, 0.25));
/// Hooks (dot across the body) sweep across; backhands (dot on the fist's
/// side) sweep out. Each steps the way its sweep goes.
pub const HOOK_RIGHT: StrikeDef = punch!("right hook", Right, (-OUT, 0.0), hold: 0.35, step: (Left, -0.15, 0.15));
pub const HOOK_LEFT: StrikeDef = punch!("left hook", Left, (OUT, 0.0), hold: 0.35, step: (Right, 0.15, 0.15));
pub const BACKHAND_RIGHT: StrikeDef = punch!("right backhand", Right, (OUT, 0.0), hold: 0.3, step: (Right, 0.15, 0.1));
pub const BACKHAND_LEFT: StrikeDef = punch!("left backhand", Left, (-OUT, 0.0), hold: 0.3, step: (Left, -0.15, 0.1));
/// Uppercut: a right hook sweeping up (dot pulled up).
pub const UPPERCUT: StrikeDef = punch!("uppercut", Right, (0.0, OUT), hold: 0.4, step: (Right, 0.0, 0.2));
/// One-two: a quick left jab, then a charged right hook.
pub const ONE_TWO: StrikeDef = StrikeDef {
    name: "one-two",
    step: step(3, Foot::Left, -0.1, 0.25, 0.2),
    keys: &[charge(Foot::Left, 0.0, 0.0, 0.05, 0.08), let_go(0.1), charge(Foot::Right, -OUT, 0.0, 0.14, 0.3), let_go(0.3)],
};

/// The fist strikes the brain knows.
pub const FIST_STRIKES: &[StrikeDef] = &[JAB_LEFT, JAB_RIGHT, HOOK_RIGHT, HOOK_LEFT, BACKHAND_RIGHT, BACKHAND_LEFT, UPPERCUT, ONE_TWO];

/// The strikes the brain picks from (and the drill cycles through) with `weapon`.
fn library(weapon: WeaponKind) -> &'static [StrikeDef] {
    match weapon {
        WeaponKind::Spear => std::slice::from_ref(&SPEAR_THRUST),
        WeaponKind::Fists => FIST_STRIKES,
        _ => SWORD_STRIKES,
    }
}

/// The drill's aims: forward, up, down (rad of pitch).
const DRILL_PITCHES: [f32; 3] = [0.0, 0.35, -0.45];

/// What the brain is doing with the hand right now.
#[derive(Clone, Copy, Debug)]
enum Plan {
    /// No follow-up planned (no foe in reach): return to guard.
    Rest,
    /// Playing `strike`'s keys: at key `key`, `t` seconds in, having started
    /// the move from `from`.
    Play { strike: StrikeDef, key: usize, t: f32, from: Vec2 },
    /// Strike done; a beat before the next, holding where it ended.
    Recover { left: f32 },
}

struct Brain {
    plan: Plan,
    /// Strikes finished (the drill uses it to pick the strike and aim).
    reps: usize,
    rng: Rng,
}

/// Guard: the dot up and a little left, so the blade stands up, tilted left.
pub const REST_HAND: Vec2 = Vec2::new(-0.07, 0.205);

/// How close a foe must be (horizontally, m) to attack it / to notice it.
const ENGAGE: f32 = 1.45;
const NOTICE: f32 = 9.0;
/// Where to stand from the foe's center (m).
const STANDOFF: f32 = 1.05;
/// With fists: right up close.
const FIST_ENGAGE: f32 = 1.1;
const FIST_STANDOFF: f32 = 0.7;

/// (engage, standoff) for `weapon`.
fn spacing_for(weapon: WeaponKind) -> (f32, f32) {
    if weapon == WeaponKind::Fists { (FIST_ENGAGE, FIST_STANDOFF) } else { (ENGAGE, STANDOFF) }
}
/// The player's body, as something a hostile human strikes at.
const PLAYER_HITTABLE: Hittable = Hittable { radius: 0.3, height: 1.8 };

/// Top speed of the small steps that reposition between strikes (m/s).
const REPOSITION_SPEED: f32 = 0.7;

/// Pick foes, steer toward them, and wield: decide this frame's mouse / LMB,
/// then step the shared weapon state machine from the eye frame.
#[allow(clippy::type_complexity)]
pub fn think_and_strike(
    time: Res<Time>,
    mut terrain: ResMut<Terrain>,
    mut armed: Query<(Entity, &mut Armed, &mut Creature, &mut Transform, Option<&Flee>, Has<Mob>)>,
    foes: Query<(Entity, &GlobalTransform, &Hittable, Has<Foe>, Has<Mob>, Has<crate::raid::Raider>), Or<(With<Foe>, With<Mob>, With<crate::raid::Raider>)>>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), (Without<FirstPerson>, Without<Core>)>,
    cores: Query<(Entity, &GlobalTransform, &Hittable), With<Core>>,
    players: Query<(Entity, &GlobalTransform), (With<FirstPerson>, Without<Armed>)>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 || armed.is_empty() {
        return;
    }
    let snapshot = snapshot_targets(&targets);
    // Hostile humans can strike the player, and the Core, too.
    let player = players.iter().next().map(|(e, tf)| (e, tf.translation()));
    let mut with_player = snapshot.clone();
    with_player.extend(player.map(|(entity, feet)| Target { entity, feet, hittable: PLAYER_HITTABLE }));
    with_player.extend(cores.iter().map(|(entity, tf, h)| Target { entity, feet: tf.translation(), hittable: *h }));
    let mut out_hits = Vec::new();
    for (me, mut a, mut c, mut tf, flee, mob) in &mut armed {
        // The nearest foe within notice range: hostile ones (raiders,
        // goblins) go for the Core's mobs (and the player); the Core's own
        // go for wild things and raiders; anyone else for `Foe`s.
        let pos = tf.translation;
        let hostile = a.hostile;
        let foe = foes
            .iter()
            .filter(|(e, _, _, _, _, _)| *e != me)
            .filter(|&(_, _, _, foe, their_mob, raider)| if hostile { their_mob } else if mob { (foe && !their_mob) || raider } else { foe })
            .map(|(e, gt, h, _, _, _)| (e, h.center(gt.translation())))
            .chain(player.filter(|_| a.hostile).map(|(e, feet)| (e, PLAYER_HITTABLE.center(feet))))
            .filter(|(_, center)| (*center - pos).with_y(0.0).length() < NOTICE)
            .min_by(|a, b| (a.1 - pos).length_squared().total_cmp(&(b.1 - pos).length_squared()))
            // No foe about: a wall in the way gets the blade instead.
            .or(a.breach.map(|p| (Entity::PLACEHOLDER, p)));

        let (engage, standoff) = spacing_for(a.combat.weapon);
        let mut engaged = false;
        let mut want_pitch = -0.15;
        let mut spacing = None;
        if let (Some((_, center)), None) = (foe, flee) {
            let to = (center - pos).with_y(0.0);
            let dist = to.length();
            let dir = to.normalize_or(Vec3::NEG_Z);
            // Close in to the standoff, then hold ground and face it.
            c.chase = Some(if dist > standoff + 0.2 { center - dir * standoff } else { pos });
            spacing = Some((center, dir, dist));
            if dist < engage + 0.6 {
                let want_yaw = (-dir.x).atan2(-dir.z);
                let diff = (want_yaw - c.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                c.yaw += diff * (10.0 * dt).min(1.0);
                tf.rotation = Quat::from_rotation_y(c.yaw);
            }
            engaged = dist < engage;
            // Look toward its middle (eased, so strokes don't all go into the ground).
            let eye = tf.transform_point(EYE);
            want_pitch = ((center.y - eye.y).atan2(dist.max(0.3)) * 0.75).clamp(-0.6, 0.3);
        } else if flee.is_none() {
            c.chase = a.goal;
        }
        if a.drill {
            engaged = true;
            want_pitch = DRILL_PITCHES[(a.brain.reps / library(a.combat.weapon).len().max(1)) % DRILL_PITCHES.len()];
        }
        a.pitch += (want_pitch - a.pitch) * (6.0 * dt).min(1.0);
        // Drop into a fighting stance while a foe is in reach (or drilling).
        let fighting = if engaged || matches!(a.brain.plan, Plan::Play { .. } | Plan::Recover { .. }) { 1.0 } else { 0.0 };
        a.fight += (fighting - a.fight) * (1.0 - (-8.0 * dt).exp());

        // Footwork while fighting: step with each cut, and between cuts
        // reposition so the next one's step carries in to the standoff
        // (back off before a chop that steps in, close up before a rising
        // cut that steps out). The drill also drifts back to its spot, so
        // it doesn't wander around the dummy.
        let footwork = match spacing {
            Some((center, dir, dist)) if (engaged && dist < standoff + 0.4) || a.drill => {
                let right = Vec3::new(-dir.z, 0.0, dir.x);
                Some(match a.brain.footwork() {
                    Some(v) => right * v.x + dir * v.y,
                    None => {
                        let next = a.brain.strike().map_or(Vec2::ZERO, |s| s.step.by);
                        let anchor = if a.drill { (center - c.home).with_y(0.0).normalize_or(dir) } else { dir };
                        let spot = center - anchor * (standoff + next.y * 0.5) - right * next.x * 0.5;
                        let v = (spot - pos).with_y(0.0) * 3.0;
                        v.clamp_length_max(REPOSITION_SPEED)
                    }
                })
            }
            _ => None,
        };
        c.driven = footwork.is_some();
        c.strafing = footwork.is_some();
        if let Some(v) = footwork {
            c.velocity = v;
        }

        let weapon = a.combat.weapon;
        let input = {
            let Armed { combat, brain, drill, .. } = &mut *a;
            brain.wield(weapon, combat.hand_offset, engaged, *drill, dt)
        };
        let view = a.view(&tf);
        let mut arrows = Vec::new();
        let targets = if a.hostile { &with_player } else { &snapshot };
        let mut world = Strikes { terrain: &mut terrain, targets, owner: Some(me), hits: &mut out_hits, arrows: &mut arrows };
        a.combat.step(input, dt, &view, &mut world);
    }
    hits.write_batch(out_hits);
}

impl Brain {
    /// This frame's input: mouse motion that moves the hand toward the
    /// plan's goal (exactly what a player's mouse would do), and LMB.
    fn wield(&mut self, weapon: WeaponKind, hand: Vec2, engaged: bool, drill: bool, dt: f32) -> WieldInput {
        // Advance the plan.
        self.plan = match self.plan {
            Plan::Rest if engaged => self.next_strike(weapon, drill, hand),
            Plan::Rest => Plan::Rest,
            Plan::Play { strike, key, t, from } => {
                let k = strike.keys[key];
                if t + dt < k.moving_time(from) + k.hold {
                    Plan::Play { strike, key, t: t + dt, from }
                } else if key + 1 < strike.keys.len() {
                    Plan::Play { strike, key: key + 1, t: 0.0, from: k.dot }
                } else {
                    self.reps += 1;
                    // A beat before the follow-up (the hand stays where the
                    // strike ended).
                    Plan::Recover { left: if drill { 0.15 } else { self.rng.range(0.1, 0.45) } }
                }
            }
            Plan::Recover { left } if left > 0.0 => Plan::Recover { left: left - dt },
            Plan::Recover { .. } if engaged => self.next_strike(weapon, drill, hand),
            Plan::Recover { .. } => Plan::Rest,
        };
        // Where the hand should be, and whether LMB is held.
        let rest = if matches!(weapon, WeaponKind::Spear | WeaponKind::Fists) { Vec2::ZERO } else { REST_HAND };
        let (goal, (lmb, rmb), follow) = match self.plan {
            Plan::Rest => (rest, (false, false), 6.0),
            // Between strikes: hold where the last one ended; the next
            // strike's first key carries the hand on from here.
            Plan::Recover { .. } => (hand, (false, false), 0.0),
            Plan::Play { strike, key, t, from } => {
                let k = strike.keys[key];
                let moving = k.moving_time(from);
                let u = if moving > 0.0 { (t / moving).min(1.0) } else { 1.0 };
                // Ease in and out, like a wrist accelerating through a cut.
                let u = u * u * (3.0 - 2.0 * u);
                (from.lerp(k.dot, u), (k.lmb, k.rmb), 60.0)
            }
        };
        let step = (goal - hand) * (1.0 - (-follow * dt).exp());
        WieldInput { mouse: Vec2::new(step.x, -step.y) / HAND_SENSITIVITY, lmb, rmb, strafe: 0.0 }
    }

    /// Footwork velocity this frame (m/s, body frame: x right, y forward),
    /// if a strike's step is under way.
    fn footwork(&self) -> Option<Vec2> {
        match self.plan {
            Plan::Play { strike, key, t, .. } if key == strike.step.key && t < strike.step.time => Some(strike.step.velocity(key, t)),
            _ => None,
        }
    }

    /// The strike being played, if any.
    fn strike(&self) -> Option<StrikeDef> {
        match self.plan {
            Plan::Play { strike, .. } => Some(strike),
            _ => None,
        }
    }

    /// Pick the next strike: the drill cycles through the library in order;
    /// in a fight, pick one at random.
    fn next_strike(&mut self, weapon: WeaponKind, drill: bool, hand: Vec2) -> Plan {
        let strikes = library(weapon);
        let strike = if drill { strikes[self.reps % strikes.len()] } else { strikes[self.rng.next() as usize % strikes.len()] };
        Plan::Play { strike, key: 0, t: 0.0, from: hand }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::combat::{SwingPhase, weapon_pose};
    use crate::generate::Flat;
    use crate::mesher::MeshSettings;

    /// Play a strike through the brain and the shared weapon system (no
    /// terrain loaded, nothing to hit) and record the blade direction in
    /// the eye frame on every frame the sword is gripped.
    fn gripped_blades(strike: StrikeDef) -> Vec<Vec3> {
        let mut terrain = Terrain::new(Arc::new(Flat { height: -100.0 }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        let mut armed = Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1);
        let view = GlobalTransform::IDENTITY;
        let dt = 1.0 / 60.0;
        let mut blades = Vec::new();
        // Settle into guard, then play the strike.
        for frame in 0..400 {
            let brain = &mut armed.brain;
            if frame == 60 {
                brain.plan = Plan::Play { strike, key: 0, t: 0.0, from: armed.combat.hand_offset };
            }
            let input = brain.wield(WeaponKind::Sword, armed.combat.hand_offset, false, false, dt);
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
            armed.combat.step(input, dt, &view, &mut world);
            if armed.combat.swing == SwingPhase::Active {
                blades.push(weapon_pose(&armed.combat).1 * Vec3::Y);
            }
        }
        blades
    }

    #[test]
    fn guard_holds_the_blade_up_and_a_little_left() {
        let mut armed = Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1);
        armed.combat.hand_offset = REST_HAND;
        let blade = weapon_pose(&armed.combat).1 * Vec3::Y;
        assert!(blade.y > 0.9 && blade.x < -0.05, "guard blade {blade}");
    }

    /// Every slash starts with the blade pointing toward its ready side, cuts
    /// through the front, and ends pointing toward its end side, staying near
    /// the plane of its line (in the eye frame).
    /// Play a strike with the given STR multipliers at a target standing in
    /// front, over ground just below the blade's reach. Returns the damage
    /// dealt and how many samples of ground it carved away.
    fn strike_with(strike: StrikeDef, power: f32, carve: f32) -> (f32, usize) {
        strike_at(strike, power, carve, 1.1, 0.0)
    }

    /// Like `strike_with`, the target standing `dist` m ahead and the eye
    /// looking `pitch` rad down.
    fn strike_at(strike: StrikeDef, power: f32, carve: f32, dist: f32, pitch: f32) -> (f32, usize) {
        strike_reaching(strike, power, carve, 1.0, dist, pitch)
    }

    /// `strike_at`, with the wielder's reach (INT's `extent`) too.
    fn strike_reaching(strike: StrikeDef, power: f32, carve: f32, extent: f32, dist: f32, pitch: f32) -> (f32, usize) {
        let palette = crate::palette::Palette::default();
        let mut terrain = Terrain::new(Arc::new(Flat { height: -1.2 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        let solid = |t: &Terrain| t.chunks.values().map(|s| (0..crate::field::SAMPLES3).filter(|&i| matches!(&*s.data, crate::field::ChunkData::Dense(d) if d.density[i] > 0)).count()).sum::<usize>();
        let before = solid(&terrain);
        let target = crate::combat::Target { entity: World::new().spawn_empty().id(), feet: Vec3::new(0.0, -1.2, -dist), hittable: Hittable { radius: 0.3, height: 1.8 } };
        let mut armed = Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1);
        armed.combat.power = power;
        armed.combat.carve = carve;
        armed.combat.extent = extent;
        let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(-pitch)));
        let dt = 1.0 / 60.0;
        let mut damage = 0.0;
        for frame in 0..400 {
            let brain = &mut armed.brain;
            if frame == 60 {
                brain.plan = Plan::Play { strike, key: 0, t: 0.0, from: armed.combat.hand_offset };
            }
            let input = brain.wield(WeaponKind::Sword, armed.combat.hand_offset, false, false, dt);
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: std::slice::from_ref(&target), owner: None, hits: &mut hits, arrows: &mut arrows };
            armed.combat.step(input, dt, &view, &mut world);
            damage += hits.iter().map(|h| h.damage).sum::<f32>();
        }
        (damage, before - solid(&terrain))
    }

    /// Play a fist strike at a foe standing at the fist standoff (its
    /// middle at eye height): the damage it took, and each punch thrown.
    fn punch_through(strike: StrikeDef) -> (f32, Vec<crate::combat::PunchKind>) {
        use crate::combat::StabPhase;
        let mut terrain = Terrain::new(Arc::new(Flat { height: -100.0 }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        let hittable = Hittable { radius: 0.3, height: 1.8 };
        let target = crate::combat::Target { entity: World::new().spawn_empty().id(), feet: Vec3::new(0.0, -hittable.height * 0.43, -FIST_STANDOFF), hittable };
        let mut armed = Armed::new(WeaponKind::Fists, Entity::PLACEHOLDER, 1);
        let (dt, view) = (1.0 / 60.0, GlobalTransform::IDENTITY);
        let (mut damage, mut thrown, mut was) = (0.0, Vec::new(), [StabPhase::Idle; 2]);
        for frame in 0..200 {
            if frame == 10 {
                armed.brain.plan = Plan::Play { strike, key: 0, t: 0.0, from: armed.combat.hand_offset };
            }
            let input = armed.brain.wield(WeaponKind::Fists, armed.combat.hand_offset, false, false, dt);
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: std::slice::from_ref(&target), owner: None, hits: &mut hits, arrows: &mut arrows };
            armed.combat.step(input, dt, &view, &mut world);
            damage += hits.iter().map(|h| h.damage).sum::<f32>();
            for (i, f) in armed.combat.fists.iter().enumerate() {
                if f.phase == StabPhase::Thrusting && was[i] != StabPhase::Thrusting {
                    thrown.push(f.kind);
                }
                was[i] = f.phase;
            }
        }
        (damage, thrown)
    }

    #[test]
    fn fist_fighters_throw_every_punch_and_land_it_up_close() {
        use crate::combat::PunchKind::*;
        let expect: [(StrikeDef, &[crate::combat::PunchKind]); 8] = [
            (JAB_LEFT, &[Jab]),
            (JAB_RIGHT, &[Jab]),
            (HOOK_RIGHT, &[Hook]),
            (HOOK_LEFT, &[Hook]),
            (BACKHAND_RIGHT, &[Backhand]),
            (BACKHAND_LEFT, &[Backhand]),
            (UPPERCUT, &[Hook]),
            (ONE_TWO, &[Jab, Hook]),
        ];
        assert_eq!(expect.len(), FIST_STRIKES.len());
        for (strike, kinds) in expect {
            let (damage, thrown) = punch_through(strike);
            assert_eq!(thrown, kinds, "{}", strike.name);
            assert!(damage > 0.0, "{} missed", strike.name);
        }
    }

    #[test]
    fn intelligence_projects_the_slash_past_the_blade() {
        // A target 3 m off is out of an average sword's reach, however strong...
        let titan = crate::stats::Stats::new(100, 10, 10);
        let (damage, _) = strike_at(HORIZONTAL_SLASH, titan.might(), titan.carve(), 3.0, 0.0);
        assert_eq!(damage, 0.0);
        // ...but an INT 100 slash reaches it.
        let sage = crate::stats::Stats::all([10, 10, 10, 10, 100, 10]);
        let (damage, _) = strike_reaching(HORIZONTAL_SLASH, sage.might(), sage.carve(), sage.extent(), 3.0, 0.0);
        assert!(damage > 0.0, "the projected slash missed");
    }

    #[test]
    fn the_slash_fades_past_its_reach() {
        // Full strength within reach, weaker just past it, nothing once the
        // force has died away.
        let (near, _) = strike_at(HORIZONTAL_SLASH, 1.0, 1.0, 1.4, 0.0);
        let (past, _) = strike_at(HORIZONTAL_SLASH, 1.0, 1.0, 2.0, 0.0);
        let (gone, _) = strike_at(HORIZONTAL_SLASH, 1.0, 1.0, 2.6, 0.0);
        assert!(near > 0.0 && past > 0.0, "near {near}, past {past}");
        // A villager's slash is brisk: it lands at full strength.
        assert!(near >= 15.0 * 0.95, "a close slash hit for only {near}");
        assert!(past < near * 0.6, "past the reach should hit weaker: near {near}, past {past}");
        assert_eq!(gone, 0.0);
    }

    #[test]
    fn strength_hits_harder() {
        let (damage, _) = strike_with(OVERHEAD_SLASH, 1.0, 1.0);
        assert!(damage > 0.0, "the overhead missed the target");
        let strong = crate::stats::Stats::new(20, 10, 10);
        let (strong_damage, _) = strike_with(OVERHEAD_SLASH, strong.might(), strong.carve());
        assert!((strong_damage / damage - strong.might()).abs() < 1e-3, "damage {damage} -> {strong_damage}");
    }

    #[test]
    fn slashes_cut_along_their_line() {
        for strike in SWORD_STRIKES {
            let line = (strike.keys[1].dot - strike.keys[0].dot).normalize();
            let blades = gripped_blades(*strike);
            assert!(blades.len() > 10, "{}: gripped for {} frames", strike.name, blades.len());
            let across = |b: Vec3| b.truncate().dot(line);
            let (first, last) = (blades[0], blades[blades.len() - 1]);
            assert!(across(first) < -0.8, "{}: starts toward the ready side: {first}", strike.name);
            assert!(across(last) > 0.3, "{}: ends toward the end side: {last}", strike.name);
            assert!(blades.iter().any(|b| b.z < -0.9), "{}: never points ahead", strike.name);
            let normal = Vec2::new(-line.y, line.x);
            for b in &blades {
                assert!(b.truncate().dot(normal).abs() < 0.3, "{}: leaves its plane: {b}", strike.name);
            }
        }
    }

    #[test]
    fn horizontal_slash_sweeps_level_from_left_to_right() {
        let blades = gripped_blades(HORIZONTAL_SLASH);
        assert!(blades.len() > 10, "the sword should be gripped for the slash ({} frames)", blades.len());
        let (first, last) = (blades[0], blades[blades.len() - 1]);
        assert!(first.x < -0.8, "starts pointing left: {first}");
        assert!(last.x > 0.3, "ends pointing right: {last}");
        for b in &blades {
            assert!(b.y.abs() < 0.3, "stays level in the eye frame: {b}");
        }
        // It passes through the front (blade pointing ahead).
        assert!(blades.iter().any(|b| b.z < -0.9), "never points ahead: {blades:?}");
    }

    /// With a follow-up planned, the hand flows from where one strike ends
    /// into the next one's start without passing back through guard; with
    /// nothing planned it settles at guard.
    #[test]
    fn strikes_flow_into_each_other_and_rest_only_when_done() {
        let mut terrain = Terrain::new(Arc::new(Flat { height: -100.0 }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        let mut armed = Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1);
        let view = GlobalTransform::IDENTITY;
        let dt = 1.0 / 60.0;
        let mut run = |armed: &mut Armed, frames: usize, engaged: bool, mut each: Box<dyn FnMut(&Armed) + '_>| {
            for _ in 0..frames {
                let input = armed.brain.wield(WeaponKind::Sword, armed.combat.hand_offset, engaged, true, dt);
                let (mut hits, mut arrows) = (Vec::new(), Vec::new());
                let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
                armed.combat.step(input, dt, &view, &mut world);
                each(armed);
            }
        };
        // Engaged: drill through the first two strikes, watching the hand.
        let (mut grips, mut near_guard_between) = (0, false);
        let mut was_active = false;
        run(&mut armed, 150, true, Box::new(|a: &Armed| {
            let active = a.combat.swing == SwingPhase::Active;
            if active && !was_active {
                grips += 1;
            }
            was_active = active;
            if grips == 1 && !active && a.combat.hand_offset.distance(REST_HAND) < 0.05 {
                near_guard_between = true;
            }
        }));
        assert!(grips >= 2, "a second strike follows ({grips} grips)");
        assert!(!near_guard_between, "the hand shouldn't return to guard between strikes");
        // Disengaged: finishes up and settles at guard.
        run(&mut armed, 300, false, Box::new(|_| {}));
        assert!(armed.combat.hand_offset.distance(REST_HAND) < 0.03, "rests at guard: {}", armed.combat.hand_offset);
    }

    /// Travel into a strike takes time in proportion to the distance, at a
    /// little under the slash's own sweep speed.
    #[test]
    fn travel_time_scales_with_distance() {
        let k = travel(-0.21, 0.0, 0.0);
        let near = k.moving_time(Vec2::new(-0.01, 0.0));
        let far = k.moving_time(Vec2::new(0.39, 0.0));
        assert!((far / near - 3.0).abs() < 0.01, "3x the distance, 3x the time ({near} vs {far})");
        let sweep = HORIZONTAL_SLASH.keys[1];
        let sweep_speed = HORIZONTAL_SLASH.keys[0].dot.distance(sweep.dot) / sweep.moving;
        assert!(TRAVEL_SPEED < sweep_speed && TRAVEL_SPEED > 0.6 * sweep_speed);
    }

    /// Elbow bend (degrees) over a strike, standing with a forward aim:
    /// (bend when the cut starts, tightest bend, straightest).
    fn elbow_over(strike: StrikeDef) -> (f32, f32, f32) {
        use crate::human::{RIG_SHOULDER, solve_arm, standing_torso};
        let mut terrain = Terrain::new(Arc::new(Flat { height: -100.0 }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        let mut armed = Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1);
        let view = GlobalTransform::IDENTITY;
        let dt = 1.0 / 60.0;
        let (mut at_grip, mut lo, mut hi, mut was) = (0.0f32, 180.0f32, 0.0f32, false);
        for frame in 0..200 {
            if frame == 40 {
                armed.brain.plan = Plan::Play { strike, key: 0, t: 0.0, from: armed.combat.hand_offset };
            }
            let playing = matches!(armed.brain.plan, Plan::Play { .. });
            let input = armed.brain.wield(WeaponKind::Sword, armed.combat.hand_offset, false, false, dt);
            let (mut hits, mut arrows) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: None, hits: &mut hits, arrows: &mut arrows };
            armed.combat.step(input, dt, &view, &mut world);
            if frame >= 40 && playing {
                let deg = solve_arm(&armed.combat, 0.0, 1.0, EYE, RIG_SHOULDER, standing_torso(&armed.combat, 0.0)).elbow_degrees();
                let gripping = armed.combat.swing == SwingPhase::Active || armed.combat.stab != crate::combat::StabPhase::Idle;
                if gripping && !was {
                    at_grip = deg;
                }
                was = gripping;
                lo = lo.min(deg);
                hi = hi.max(deg);
            }
        }
        (at_grip, lo, hi)
    }

    /// Every strike starts with the elbow bent and extends through the cut
    /// (a locked-straight arm from start to finish looks wrong).
    #[test]
    fn elbow_bends_then_extends_in_every_strike() {
        for strike in SWORD_STRIKES {
            let (at_grip, lo, hi) = elbow_over(*strike);
            assert!(at_grip < 135.0, "{}: elbow {at_grip:.0} deg when the cut starts (should be bent)", strike.name);
            assert!(hi > 160.0, "{}: never extends (max {hi:.0} deg)", strike.name);
            assert!(lo > 45.0, "{}: folds too far ({lo:.0} deg)", strike.name);
        }
    }

    /// Each strike steps the way its cut travels (a cut to the right steps
    /// right, a chop down steps in, a rising cut steps out), and playing it
    /// through the brain covers exactly its step.
    #[test]
    fn footwork_follows_the_cut() {
        for strike in SWORD_STRIKES.iter().chain([&SPEAR_THRUST]) {
            let mut brain = Brain { plan: Plan::Play { strike: *strike, key: 0, t: 0.0, from: Vec2::ZERO }, reps: 0, rng: Rng(1) };
            let dt = 1.0 / 60.0;
            let mut moved = Vec2::ZERO;
            for _ in 0..200 {
                moved += brain.footwork().unwrap_or(Vec2::ZERO) * dt;
                brain.wield(strike_weapon(strike), Vec2::ZERO, false, false, dt);
            }
            assert!(moved.distance(strike.step.by) < 0.03, "{}: moved {moved}, meant {}", strike.name, strike.step.by);
            if strike.name != SPEAR_THRUST.name {
                // Slash: the hand's motion (x right, y up) maps to a step
                // (x right, y forward) with up turned to back.
                let cut = strike.keys[1].dot - strike.keys[0].dot;
                let along = Vec2::new(cut.x, -cut.y).normalize();
                assert!(strike.step.by.normalize().dot(along) > 0.95, "{}: steps {} for a cut along {along}", strike.name, strike.step.by);
            } else {
                assert!(strike.step.by.y > 0.2, "{}: thrusts lunge in", strike.name);
            }
        }
    }

    fn strike_weapon(strike: &StrikeDef) -> WeaponKind {
        if strike.name == SPEAR_THRUST.name { WeaponKind::Spear } else { WeaponKind::Sword }
    }
}
