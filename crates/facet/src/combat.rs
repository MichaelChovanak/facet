//! Directional melee, in the style of Mordhau / Chivalry: the direction the
//! mouse last moved picks the direction of the next swing.
//!
//! - **Aim tracking.** Mouse motion is accumulated with a short decay
//!   (`AIM_DECAY`), so "the direction the mouse last moved" means a recent
//!   flick, not sub-pixel jitter. `Combat::aim` is that direction in screen
//!   space (x right, y up); it holds while the mouse is still.
//! - **Swing.** LMB commits a swing along `aim` (or against it, see
//!   `SWING_FOLLOWS_MOUSE`): Windup (the blade draws back to the opposite
//!   side) → Release (it sweeps across the view) → Recover (back to guard).
//! - **Hits.** During Release the blade's edge is swept in sub-steps so a fast
//!   swing can't skip a target: `Hittable` creatures it passes through get a
//!   `CombatHit` message (once per swing); the first terrain it meets is
//!   carved with a sword mark along the swing and the blade bounces off.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::human::HumanAssets;
use crate::lowpoly::MeshBuilder;
use crate::player::{FirstPerson, FirstPersonCamera};
use crate::query::{Brush, Shape, segment_distance};
use crate::slash::{Slash, SlashKind};
use crate::terrain::{Terrain, TerrainSet};

/// true: the swing travels the way the mouse moved (flick down → overhead
/// chop, flick right → left-to-right slash). false: Mordhau's convention,
/// the attack comes FROM that side (flick down → rising underhand).
pub const SWING_FOLLOWS_MOUSE: bool = true;
/// Mouse motion older than about this (s) stops counting toward the aim.
const AIM_DECAY: f32 = 0.1;
/// Pixels of recent motion needed before the aim changes (ignores jitter).
const AIM_THRESHOLD: f32 = 6.0;
/// Blade length (m) and how much thickness counts as touching.
const BLADE: f32 = 1.05;
const EDGE: f32 = 0.06;
/// Swing arc (radians) either side of straight ahead.
const ARC_START: f32 = -1.95;
const ARC_END: f32 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingState {
    Idle,
    Windup,
    Release,
    Recover,
}

impl SwingState {
    fn duration(self) -> f32 {
        match self {
            SwingState::Idle => f32::INFINITY,
            SwingState::Windup => 0.16,
            SwingState::Release => 0.24,
            SwingState::Recover => 0.3,
        }
    }
}

#[derive(Resource)]
pub struct Combat {
    /// Sword out (the demo toggles this; build tools are off while it's on).
    pub enabled: bool,
    /// Direction of recent mouse motion, screen space (x right, y up).
    pub aim: Vec2,
    acc: Vec2,
    pub state: SwingState,
    /// Progress through the current state, 0..1.
    pub t: f32,
    /// The committed swing direction (screen space) of the current swing.
    pub swing: Vec2,
    /// Arc angle the release reached (Recover blends back from here).
    end_angle: f32,
    hit_terrain: bool,
    hit: Vec<Entity>,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            enabled: false,
            aim: Vec2::NEG_Y,
            acc: Vec2::ZERO,
            state: SwingState::Idle,
            t: 0.0,
            swing: Vec2::NEG_Y,
            end_angle: ARC_END,
            hit_terrain: false,
            hit: Vec::new(),
        }
    }
}

impl Combat {
    /// Start a swing along screen direction `dir` (x right, y up), if not
    /// already swinging. LMB calls this with the tracked aim.
    pub fn attack(&mut self, dir: Vec2) -> bool {
        if !self.enabled || self.state != SwingState::Idle {
            return false;
        }
        self.swing = dir.normalize_or(Vec2::NEG_Y);
        self.state = SwingState::Windup;
        self.t = 0.0;
        self.hit.clear();
        self.hit_terrain = false;
        true
    }
}

/// Something a swing can hit: an upright capsule from its feet.
#[derive(Component, Clone, Copy)]
pub struct Hittable {
    pub radius: f32,
    pub height: f32,
}

/// A swing connected with `target`: the blade was moving in world
/// direction `dir`, struck at `point`, swung by someone standing at `from`.
#[derive(Message, Clone, Copy, Debug)]
pub struct CombatHit {
    pub target: Entity,
    pub dir: Vec3,
    pub point: Vec3,
    pub from: Vec3,
}

impl CombatHit {
    /// Horizontal knockback direction: away from the attacker, plus the
    /// sideways part of the swing (a slash carries the target along with it;
    /// an overhead chop, whose blade moves back toward the attacker, doesn't
    /// pull the target in).
    pub fn push_dir(&self) -> Vec3 {
        let away = (self.point - self.from).with_y(0.0).normalize_or_zero();
        let swing = self.dir.with_y(0.0);
        let sideways = swing - away * swing.dot(away);
        (away + sideways).normalize_or(away)
    }
}

/// The first-person sword (child of the camera).
#[derive(Component)]
struct SwordView;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Combat>()
            .add_message::<CombatHit>()
            .add_systems(Update, (attach_sword, track_aim, start_swing, swing).chain().after(TerrainSet));
    }
}

fn locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

fn attach_sword(
    mut commands: Commands,
    cams: Query<Entity, Added<FirstPersonCamera>>,
    assets: Res<HumanAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for cam in &cams {
        // Built along +Y from the hand: grip, crossguard, blade, pommel.
        let mut b = MeshBuilder::new();
        let leather = Color::srgb(0.32, 0.20, 0.12);
        let iron = Color::srgb(0.42, 0.42, 0.45);
        let steel = Color::srgb(0.80, 0.82, 0.86);
        b.prism(Vec3::Y * -0.06, Vec3::Y * 0.1, 0.017, 0.017, 6, 1.0, leather);
        b.blob(Vec3::Y * -0.08, Vec3::splat(0.025), 0.05, 5, iron, |_| true);
        b.cuboid(Vec3::Y * 0.11, Vec3::new(0.085, 0.013, 0.02), iron);
        b.prism(Vec3::Y * 0.12, Vec3::Y * (0.12 + BLADE * 0.86), 0.026, 0.004, 4, 0.22, steel);
        let sword = commands
            .spawn((SwordView, Mesh3d(meshes.add(b.build())), MeshMaterial3d(assets.material.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster))
            .id();
        commands.entity(cam).add_child(sword);
    }
}

fn track_aim(time: Res<Time>, motion: Res<AccumulatedMouseMotion>, cursors: Query<&CursorOptions>, mut combat: ResMut<Combat>) {
    if !locked(&cursors) {
        return;
    }
    let decay = (-time.delta_secs() / AIM_DECAY).exp();
    // Screen y grows downward; aim y is up.
    combat.acc = combat.acc * decay + Vec2::new(motion.delta.x, -motion.delta.y);
    if combat.acc.length() > AIM_THRESHOLD {
        combat.aim = combat.acc.normalize();
    }
}

fn start_swing(mouse: Res<ButtonInput<MouseButton>>, cursors: Query<&CursorOptions>, mut combat: ResMut<Combat>) {
    if !locked(&cursors) || !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let dir = if SWING_FOLLOWS_MOUSE { combat.aim } else { -combat.aim };
    combat.attack(dir);
}

/// Hand position and blade direction (camera space) at arc angle `a` for a
/// swing along screen direction `d`: the blade sweeps in the plane spanned
/// by "straight ahead" and `d`.
fn arc_pose(d: Vec2, a: f32) -> (Vec3, Vec3) {
    let d3 = Vec3::new(d.x, d.y, 0.0);
    let fwd = Vec3::NEG_Z;
    let blade = (fwd * a.cos() + d3 * a.sin()).normalize();
    let hand = Vec3::new(0.05, -0.2, -0.45) + d3 * 0.18 * a.sin() + fwd * 0.08 * a.cos();
    (hand, blade)
}

/// Guard pose: sword held low right, tip up and in.
fn rest_pose() -> (Vec3, Vec3) {
    (Vec3::new(0.32, -0.32, -0.55), Vec3::new(-0.25, 0.85, -0.45).normalize())
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blend(a: (Vec3, Vec3), b: (Vec3, Vec3), t: f32) -> (Vec3, Vec3) {
    (a.0.lerp(b.0, t), a.1.lerp(b.1, t).normalize())
}

#[allow(clippy::too_many_arguments)]
fn swing(
    time: Res<Time>,
    mut combat: ResMut<Combat>,
    mut terrain: ResMut<Terrain>,
    mut swords: Query<(&mut Transform, &mut Visibility), With<SwordView>>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let Ok((mut sword_tf, mut vis)) = swords.single_mut() else { return };
    *vis = if combat.enabled { Visibility::Inherited } else { Visibility::Hidden };
    let Ok(cam) = cams.single() else { return };
    if !combat.enabled {
        combat.state = SwingState::Idle;
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let t_prev = combat.t;
    combat.t += dt / combat.state.duration();
    let d = combat.swing;
    let angle = |t: f32| ARC_START + (ARC_END - ARC_START) * ease(t);

    let pose = match combat.state {
        SwingState::Idle => rest_pose(),
        SwingState::Windup => blend(rest_pose(), arc_pose(d, ARC_START), ease(combat.t)),
        SwingState::Release => {
            // Sweep the edge from last frame's angle to this one in sub-steps.
            let (a0, a1) = (angle(t_prev), angle(combat.t.min(1.0)));
            for k in 1..=4 {
                let a = a0 + (a1 - a0) * k as f32 / 4.0;
                let (hand, blade) = arc_pose(d, a);
                let hand_w = cam.transform_point(hand);
                let blade_w = cam.rotation() * blade;
                let tip_w = hand_w + blade_w * BLADE;
                // Which way the edge is moving (d/da of the blade direction).
                let motion_w = (cam.rotation() * (Vec3::NEG_Z * -a.sin() + Vec3::new(d.x, d.y, 0.0) * a.cos())).normalize_or_zero();

                for (e, tf, h) in &targets {
                    if combat.hit.contains(&e) {
                        continue;
                    }
                    let feet = tf.translation();
                    let (lo, hi) = (feet + Vec3::Y * h.radius, feet + Vec3::Y * (h.height - h.radius).max(h.radius));
                    let (dist, point) = segment_distance(hand_w, tip_w, lo, hi);
                    if dist < h.radius + EDGE {
                        combat.hit.push(e);
                        hits.write(CombatHit { target: e, dir: motion_w, point, from: cam.translation() });
                    }
                }
                if !combat.hit_terrain {
                    if let Some(hit) = terrain.raycast(hand_w, blade_w, BLADE) {
                        // Bite into the terrain along the swing, then bounce off.
                        let mark = Slash::new(SlashKind::Sword, hit.point, hit.normal, motion_w, 0.55);
                        terrain.sculpt(Shape::Slash(mark), Brush::Remove);
                        combat.hit_terrain = true;
                        combat.end_angle = a;
                        combat.state = SwingState::Recover;
                        combat.t = 0.0;
                        break;
                    }
                }
            }
            if combat.state == SwingState::Release {
                combat.end_angle = a1;
                arc_pose(d, a1)
            } else {
                arc_pose(d, combat.end_angle)
            }
        }
        SwingState::Recover => blend(arc_pose(d, combat.end_angle), rest_pose(), ease(combat.t)),
    };

    if combat.t >= 1.0 {
        combat.t = 0.0;
        combat.state = match combat.state {
            SwingState::Windup => SwingState::Release,
            SwingState::Release => {
                combat.end_angle = ARC_END;
                SwingState::Recover
            }
            _ => SwingState::Idle,
        };
    }

    let (hand, blade) = pose;
    sword_tf.translation = hand;
    // Blade along the pose direction, its flat facing the swing plane.
    let edge = Vec3::new(d.x, d.y, 0.0).cross(Vec3::NEG_Z).normalize_or(Vec3::X);
    let x = edge.reject_from(blade).normalize_or(blade.any_orthonormal_vector());
    sword_tf.rotation = Quat::from_mat3(&Mat3::from_cols(x, blade, x.cross(blade)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(dir: Vec3) -> CombatHit {
        CombatHit { target: Entity::PLACEHOLDER, dir, point: Vec3::new(0.0, 0.5, -2.0), from: Vec3::new(0.0, 1.6, 0.0) }
    }

    #[test]
    fn knockback_never_pulls_the_target_toward_the_attacker() {
        // Overhead chop: the blade moves down and back toward the attacker.
        let chop = hit(Vec3::new(0.0, -0.7, 0.7).normalize());
        assert!(chop.push_dir().z < -0.9, "chop should push away (-z), got {}", chop.push_dir());
        // Left-to-right slash: away, and carried to the right.
        let slash = hit(Vec3::X);
        let p = slash.push_dir();
        assert!(p.z < 0.0 && p.x > 0.5, "slash should push away and right, got {p}");
    }
}
