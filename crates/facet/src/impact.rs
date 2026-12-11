//! Impact: what makes a blow feel like it landed. Two effects, both driven
//! by the same [`CombatHit`] and [`Died`] messages everything else reads:
//!
//! - **Hitstop**: when the player's blow lands, the world slows hard
//!   ([`STOP_SPEED`] of normal, `Time<Virtual>`'s relative speed) for a few
//!   hundredths of a second, longer for a crit, a technique or a kill.
//!   Only the world: the player walks and looks on its own unslowed step
//!   (`player::own_dt`), so a stop never reads as a dropped frame. Hits
//!   close together don't add up: the stop lasts as long as the longest
//!   one asked for ([`Feel::stop`]), and after one ends the next can't
//!   start for [`STOP_REST`] s, unless it's a kill, so a horde under your
//!   blade can't chain them into a stutter. Being hurt shakes, but doesn't
//!   stop. It's timed in real time (`Time<Real>`), which `--fixed` and
//!   `--headless` step exactly, so runs still repeat.
//! - **Screen shake**: blows given and taken add *trauma* (0 to 1) that
//!   fades away at [`TRAUMA_FADE`] a second; the camera turns by trauma²
//!   times a smooth wobble (a few sine waves, from real time, so it shakes
//!   through a hitstop too), so small hits barely nudge it and big ones
//!   rattle it. Only the camera moves: blows are still wielded from the
//!   eye (`FirstPerson::eye`), so shake never throws your aim.
//!
//! A blow the player rolled clear of (`Health::immune`) does neither.
//! `Feel::hitstop` and `Feel::shake` turn them off (the demo's `--calm`).

use bevy::prelude::*;

use crate::combat::CombatHit;
use crate::player::{FirstPerson, FirstPersonCamera, PlayerSet};
use crate::stats::{DamageSet, Died, Health};

/// How fast the world runs during a hitstop (a fraction of normal).
pub const STOP_SPEED: f32 = 0.1;
/// A landed blow's hitstop (real s).
pub const STOP_HIT: f32 = 0.035;
/// Added for a crit, and for a technique.
pub const STOP_CRIT: f32 = 0.02;
pub const STOP_TECHNIQUE: f32 = 0.015;
/// A killing blow's hitstop.
pub const STOP_KILL: f32 = 0.06;
/// After a hitstop, how long (real s) before another (a kill's excepted).
pub const STOP_REST: f32 = 0.2;
/// Trauma fades by this much a second.
pub const TRAUMA_FADE: f32 = 1.6;
/// The camera's turn at full trauma (radians): yaw, pitch, roll.
const SHAKE_MAX: Vec3 = Vec3::new(0.03, 0.035, 0.05);

/// Hitstop and screen shake: the settings and where they stand.
#[derive(Resource, Clone, Debug)]
pub struct Feel {
    /// Hitstops on (default true).
    pub hitstop: bool,
    /// Screen shake strength (1 normal, 0 off).
    pub shake: f32,
    /// Real seconds of hitstop left.
    pub stop_left: f32,
    /// Real seconds before another hitstop may start.
    pub rest: f32,
    /// Screen-shake trauma, 0..1.
    pub trauma: f32,
    /// We slowed `Time<Virtual>` and owe it its normal speed back.
    slowed: bool,
}

impl Default for Feel {
    fn default() -> Self {
        Self { hitstop: true, shake: 1.0, stop_left: 0.0, rest: 0.0, trauma: 0.0, slowed: false }
    }
}

impl Feel {
    /// No hitstops and no shake (the demo's `--calm`).
    pub fn calm() -> Self {
        Self { hitstop: false, shake: 0.0, ..default() }
    }

    /// Ask for a hitstop this long: the longest asked for wins (they don't
    /// add up), and none starts while resting from the last.
    pub fn stop(&mut self, secs: f32) {
        if self.hitstop && (self.stop_left > 0.0 || self.rest <= 0.0) {
            self.stop_left = self.stop_left.max(secs);
        }
    }

    /// A kill's hitstop: comes even while resting from the last.
    pub fn stop_for_kill(&mut self) {
        if self.hitstop {
            self.stop_left = self.stop_left.max(STOP_KILL);
        }
    }

    /// Add trauma (capped at 1).
    pub fn jolt(&mut self, trauma: f32) {
        self.trauma = (self.trauma + trauma).min(1.0);
    }

    /// The camera's shake right now, as yaw, pitch and roll (radians), `t`
    /// being real seconds since startup.
    pub fn wobble(&self, t: f32) -> Vec3 {
        let k = self.trauma * self.trauma * self.shake;
        // Incommensurate frequencies: a smooth, unrepeating wobble.
        let wave = |f1: f32, f2: f32, p: f32| 0.6 * (t * f1 + p).sin() + 0.4 * (t * f2 + p * 1.7).sin();
        SHAKE_MAX * k * Vec3::new(wave(37.0, 59.0, 0.0), wave(41.0, 67.0, 1.3), wave(29.0, 53.0, 2.9))
    }

    /// Run the clocks by `dt` real seconds.
    fn tick(&mut self, dt: f32) {
        if self.stop_left > 0.0 {
            self.stop_left = (self.stop_left - dt).max(0.0);
            if self.stop_left <= 0.0 {
                self.rest = STOP_REST;
            }
        } else {
            self.rest = (self.rest - dt).max(0.0);
        }
        self.trauma = (self.trauma - TRAUMA_FADE * dt).max(0.0);
    }
}

pub struct ImpactPlugin;

impl Plugin for ImpactPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Feel>()
            .add_systems(Update, shake_camera.after(PlayerSet))
            .add_systems(PostUpdate, (react, hitstop).chain().after(DamageSet));
    }
}

/// Blows the player gave or took ask for hitstops and shake.
fn react(mut feel: ResMut<Feel>, mut hits: MessageReader<CombatHit>, mut died: MessageReader<Died>, players: Query<(Entity, Option<&Health>), With<FirstPerson>>) {
    let Ok((me, health)) = players.single() else {
        hits.clear();
        died.clear();
        return;
    };
    let immune = health.is_some_and(|h| h.immune > 0.0);
    for hit in hits.read() {
        if hit.target == me {
            if immune {
                continue;
            }
            // Bigger blows, a bigger jolt: a fifth of your health is a hard one.
            let share = health.map_or(0.2, |h| hit.damage / h.max.max(1.0));
            feel.jolt(0.3 + 1.5 * share.min(0.4));
        } else if hit.by == Some(me) {
            feel.stop(STOP_HIT + if hit.crit { STOP_CRIT } else { 0.0 } + if hit.technique { STOP_TECHNIQUE } else { 0.0 });
            feel.jolt(if hit.crit { 0.25 } else { 0.14 });
        }
    }
    for d in died.read() {
        if d.hit.by == Some(me) && d.entity != me {
            feel.stop_for_kill();
            feel.jolt(0.12);
        }
    }
}

/// Slow the world while a hitstop lasts; give it back its speed after.
fn hitstop(real: Res<Time<Real>>, mut feel: ResMut<Feel>, mut time: ResMut<Time<Virtual>>) {
    let stopping = feel.stop_left > 0.0;
    if stopping != feel.slowed {
        time.set_relative_speed(if stopping { STOP_SPEED } else { 1.0 });
        feel.slowed = stopping;
    }
    feel.tick(real.delta_secs().min(0.1));
}

/// Turn the camera by the shake (after the player's look has set it).
fn shake_camera(real: Res<Time<Real>>, feel: Res<Feel>, players: Query<(&FirstPerson, &Children)>, mut cams: Query<&mut Transform, With<FirstPersonCamera>>) {
    if feel.trauma <= 0.0 || feel.shake <= 0.0 {
        return;
    }
    let w = feel.wobble(real.elapsed_secs());
    for (fp, children) in &players {
        // (Idle: the camera is someone else's, and nothing resets it each frame.)
        if fp.idle {
            continue;
        }
        for child in children.iter() {
            if let Ok(mut cam) = cams.get_mut(child) {
                cam.rotation = Quat::from_euler(EulerRot::YXZ, w.x, w.y, w.z) * cam.rotation;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hitstops_last_the_longest_asked_for_not_the_sum() {
        let mut f = Feel::default();
        f.stop(0.05);
        f.stop(0.08);
        f.stop(0.03);
        assert_eq!(f.stop_left, 0.08);
        f.tick(0.05);
        assert!((f.stop_left - 0.03).abs() < 1e-6);
        f.tick(0.05);
        assert_eq!(f.stop_left, 0.0);
    }

    #[test]
    fn hitstops_rest_between_except_for_kills() {
        let mut f = Feel::default();
        f.stop(STOP_HIT);
        f.tick(STOP_HIT + 0.001);
        f.stop(STOP_HIT);
        assert_eq!(f.stop_left, 0.0, "too soon after the last");
        f.stop_for_kill();
        assert_eq!(f.stop_left, STOP_KILL, "a kill always lands");
        f.tick(STOP_KILL + 0.001);
        f.tick(STOP_REST);
        f.stop(STOP_HIT);
        assert_eq!(f.stop_left, STOP_HIT, "rested: the next one comes");
    }

    #[test]
    fn hitstops_can_be_turned_off() {
        let mut f = Feel { hitstop: false, ..default() };
        f.stop(0.1);
        assert_eq!(f.stop_left, 0.0);
    }

    #[test]
    fn shake_grows_with_trauma_squared_and_fades() {
        let peak = |trauma: f32| {
            let f = Feel { trauma, ..default() };
            (0..400).map(|i| f.wobble(i as f32 * 0.01).length()).fold(0.0, f32::max)
        };
        assert_eq!(peak(0.0), 0.0);
        let (small, big) = (peak(0.3), peak(0.6));
        assert!((big / small - 4.0).abs() < 0.05, "twice the trauma should shake four times as hard ({small} vs {big})");
        assert!(big < SHAKE_MAX.length(), "never past the cap");
        let mut f = Feel::default();
        f.jolt(0.7);
        f.jolt(0.7);
        assert_eq!(f.trauma, 1.0);
        f.tick(1.0 / TRAUMA_FADE);
        assert_eq!(f.trauma, 0.0);
    }

    #[test]
    fn no_shake_when_turned_down() {
        let f = Feel { trauma: 1.0, shake: 0.0, ..default() };
        assert_eq!(f.wobble(0.37), Vec3::ZERO);
    }
}
