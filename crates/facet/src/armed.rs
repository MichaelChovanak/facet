//! Armed humans: each carries its own [`Combat`] and drives it with the same
//! [`WieldInput`] a player gives (mouse motion + LMB), produced by a small
//! brain instead of a mouse. The weapon state machine, hit tests and terrain
//! strikes are the player's code, stepped from the human's eye frame, so a
//! villager's swing is the exact motion the player would make.
//!
//! The body side (the right arm reaching the hand, the held weapon) is posed
//! in `human::pose_armed` from [`weapon_pose`](crate::combat::weapon_pose).

use bevy::prelude::*;

use crate::combat::{Combat, CombatHit, Foe, HAND_MAX_RADIUS_GRIPPED, HAND_SENSITIVITY, Hittable, Strikes, WeaponKind, WieldInput, snapshot_targets};
use crate::creature::Creature;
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
    brain: Brain,
}

impl Armed {
    pub fn new(weapon: WeaponKind, visual: Entity, seed: u32) -> Self {
        let mut combat = Combat::default();
        combat.equip(weapon);
        combat.enabled = true;
        Self { combat, pitch: 0.0, visual, brain: Brain { plan: Plan::Rest, rng: Rng(seed.wrapping_mul(747_796_405) | 1) } }
    }

    /// The eye frame (world) the weapon is wielded from: the head's eye
    /// position, facing the body's heading, tilted by `pitch`.
    pub fn view(&self, root: &Transform) -> GlobalTransform {
        GlobalTransform::from(Transform { translation: root.transform_point(EYE), rotation: root.rotation * Quat::from_rotation_x(self.pitch), scale: Vec3::ONE })
    }
}

/// What the brain is doing with the hand right now.
#[derive(Clone, Copy, Debug)]
enum Plan {
    /// No foe close enough: weapon carried low.
    Rest,
    /// Moving the hand to where the attack starts (no LMB yet).
    Wind { left: f32, from: Vec2, to: Vec2 },
    /// LMB held, hand sweeping `from` → `to` over `dur` (sword), or dragged
    /// out and held (spear charge).
    Strike { t: f32, dur: f32, from: Vec2, to: Vec2 },
    /// LMB released; wait before the next attack.
    Recover { left: f32 },
}

struct Brain {
    plan: Plan,
    rng: Rng,
}

/// How close a foe must be (horizontally, m) to attack it / to notice it.
const ENGAGE: f32 = 1.45;
const NOTICE: f32 = 9.0;
/// Where to stand from the foe's center (m).
const STANDOFF: f32 = 1.05;
/// Hand goal while resting: weapon carried low and forward.
const REST_HAND: Vec2 = Vec2::new(0.03, -0.2);

/// Pick foes, steer toward them, and wield: decide this frame's mouse / LMB,
/// then step the shared weapon state machine from the eye frame.
#[allow(clippy::type_complexity)]
pub fn think_and_strike(
    time: Res<Time>,
    mut terrain: ResMut<Terrain>,
    mut armed: Query<(Entity, &mut Armed, &mut Creature, &mut Transform, Option<&Flee>)>,
    foes: Query<(Entity, &GlobalTransform, &Hittable), With<Foe>>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 || armed.is_empty() {
        return;
    }
    let snapshot = snapshot_targets(&targets);
    let mut out_hits = Vec::new();
    for (me, mut a, mut c, mut tf, flee) in &mut armed {
        // The nearest foe within notice range.
        let pos = tf.translation;
        let foe = foes
            .iter()
            .filter(|(e, _, _)| *e != me)
            .map(|(e, gt, h)| (e, h.center(gt.translation())))
            .filter(|(_, center)| (*center - pos).with_y(0.0).length() < NOTICE)
            .min_by(|a, b| (a.1 - pos).length_squared().total_cmp(&(b.1 - pos).length_squared()));

        let mut engaged = false;
        let mut want_pitch = -0.15;
        if let (Some((_, center)), None) = (foe, flee) {
            let to = (center - pos).with_y(0.0);
            let dist = to.length();
            let dir = to.normalize_or(Vec3::NEG_Z);
            // Close in to the standoff, then hold ground and face it.
            c.chase = Some(if dist > STANDOFF + 0.2 { center - dir * STANDOFF } else { pos });
            if dist < ENGAGE + 0.6 {
                let want_yaw = (-dir.x).atan2(-dir.z);
                let diff = (want_yaw - c.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                c.yaw += diff * (10.0 * dt).min(1.0);
                tf.rotation = Quat::from_rotation_y(c.yaw);
            }
            engaged = dist < ENGAGE;
            // Look toward its middle (eased, so strokes don't all go into the ground).
            let eye = tf.transform_point(EYE);
            want_pitch = ((center.y - eye.y).atan2(dist.max(0.3)) * 0.75).clamp(-0.6, 0.3);
        } else if flee.is_none() {
            c.chase = None;
        }
        a.pitch += (want_pitch - a.pitch) * (6.0 * dt).min(1.0);

        let weapon = a.combat.weapon;
        let input = {
            let Armed { combat, brain, .. } = &mut *a;
            brain.wield(weapon, combat.hand_offset, engaged, dt)
        };
        let view = a.view(&tf);
        let mut arrows = Vec::new();
        let mut world = Strikes { terrain: &mut terrain, targets: &snapshot, owner: Some(me), hits: &mut out_hits, arrows: &mut arrows };
        a.combat.step(input, dt, &view, &mut world);
    }
    hits.write_batch(out_hits);
}

impl Brain {
    /// This frame's input: mouse motion that moves the hand toward the
    /// plan's goal (exactly what a player's mouse would do), and LMB.
    fn wield(&mut self, weapon: WeaponKind, hand: Vec2, engaged: bool, dt: f32) -> WieldInput {
        // Advance the plan.
        self.plan = match self.plan {
            Plan::Rest if engaged => self.new_attack(weapon),
            Plan::Rest => Plan::Rest,
            Plan::Wind { left, from, to } if left > 0.0 => Plan::Wind { left: left - dt, from, to },
            Plan::Wind { from, to, .. } => {
                let dur = if weapon == WeaponKind::Spear { 0.4 } else { self.rng.range(0.24, 0.32) };
                Plan::Strike { t: 0.0, dur, from, to }
            }
            Plan::Strike { t, dur, from, to } if t < dur + 0.06 => Plan::Strike { t: t + dt, dur, from, to },
            Plan::Strike { .. } => Plan::Recover { left: self.rng.range(0.45, 0.9) },
            Plan::Recover { left } if left > 0.0 => Plan::Recover { left: left - dt },
            Plan::Recover { .. } if engaged => self.new_attack(weapon),
            Plan::Recover { .. } => Plan::Rest,
        };
        // Where the hand should be, and whether LMB is held.
        let (goal, lmb, follow) = match self.plan {
            Plan::Rest => (if weapon == WeaponKind::Spear { Vec2::ZERO } else { REST_HAND }, false, 5.0),
            Plan::Wind { from, .. } => (from, false, 14.0),
            Plan::Strike { t, dur, from, to } => match weapon {
                // Spear: drag out and hold while LMB is down; release to thrust.
                WeaponKind::Spear => (to, t < dur, 18.0),
                _ => (from.lerp(to, (t / dur).min(1.0)), true, 40.0),
            },
            Plan::Recover { .. } => (Vec2::new(0.0, -0.08), false, 6.0),
        };
        let step = (goal - hand) * (1.0 - (-follow * dt).exp());
        WieldInput { mouse: Vec2::new(step.x, -step.y) / HAND_SENSITIVITY, lmb, strafe: 0.0 }
    }

    fn new_attack(&mut self, weapon: WeaponKind) -> Plan {
        // Swing from one of the upper / side directions across the body.
        let angles = [0.35f32, 0.8, 1.57, 2.35, 2.8, -0.2, 3.34];
        let a = angles[(self.rng.next() as usize) % angles.len()] + self.rng.range(-0.15, 0.15);
        let d = Vec2::new(a.cos(), a.sin());
        match weapon {
            WeaponKind::Spear => {
                // Pull back toward one side; release thrusts at the crosshair.
                let pull = Vec2::new(self.rng.range(-0.15, 0.15), -0.4).normalize() * 0.42;
                Plan::Wind { left: 0.05, from: Vec2::ZERO, to: pull }
            }
            _ => Plan::Wind { left: self.rng.range(0.22, 0.32), from: d * 0.2, to: -d * HAND_MAX_RADIUS_GRIPPED * 0.92 },
        }
    }
}
