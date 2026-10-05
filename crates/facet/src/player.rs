//! Kinematic first-person controller: a capsule that walks on the terrain's
//! render triangles. The player entity's Transform is the FEET position and
//! carries the yaw; the `FirstPersonCamera` child carries the pitch.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::query::Contact;
use crate::terrain::{StreamAnchor, Terrain, TerrainSet};

#[derive(Component)]
#[require(StreamAnchor, Transform, Visibility)]
pub struct FirstPerson {
    pub yaw: f32,
    pub pitch: f32,
    pub velocity: Vec3,
    pub grounded: bool,
    /// Noclip flight.
    pub flying: bool,
    /// Waiting for terrain under the spawn point before dropping in.
    pub placed: bool,
    pub tuning: Tuning,
}

#[derive(Clone)]
pub struct Tuning {
    pub radius: f32,
    pub height: f32,
    pub eye_height: f32,
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub fly_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub ground_accel: f32,
    pub air_accel: f32,
    /// Contacts with normal.y above this count as floor (no sliding).
    pub walkable: f32,
    pub mouse_sensitivity: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            radius: 0.35,
            height: 1.8,
            eye_height: 1.65,
            walk_speed: 5.0,
            sprint_speed: 9.0,
            fly_speed: 25.0,
            jump_speed: 6.5,
            gravity: 20.0,
            ground_accel: 14.0,
            air_accel: 3.0,
            walkable: 0.6,
            mouse_sensitivity: 0.0022,
        }
    }
}

impl Default for FirstPerson {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            velocity: Vec3::ZERO,
            grounded: false,
            flying: false,
            placed: false,
            tuning: Tuning::default(),
        }
    }
}

impl FirstPerson {
    pub fn look_dir(&self) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) * Vec3::NEG_Z
    }
}

#[derive(Component)]
pub struct FirstPersonCamera;

pub struct FirstPersonPlugin;

impl Plugin for FirstPersonPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (grab_cursor, look, place_on_ground, toggle_fly, walk).chain().after(TerrainSet),
        );
    }
}

pub fn cursor_locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

/// Click to capture the mouse, Esc to release.
fn grab_cursor(mouse: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>, mut cursors: Query<&mut CursorOptions>) {
    for mut cursor in &mut cursors {
        if mouse.just_pressed(MouseButton::Left) && cursor.grab_mode == CursorGrabMode::None {
            cursor.grab_mode = CursorGrabMode::Locked;
            cursor.visible = false;
        }
        if keys.just_pressed(KeyCode::Escape) {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    cursors: Query<&CursorOptions>,
    mut players: Query<(&mut FirstPerson, &mut Transform, &Children)>,
    mut cams: Query<&mut Transform, (With<FirstPersonCamera>, Without<FirstPerson>)>,
) {
    let locked = cursor_locked(&cursors);
    for (mut fp, mut tf, children) in &mut players {
        if locked {
            let k = fp.tuning.mouse_sensitivity;
            fp.yaw -= motion.delta.x * k;
            fp.pitch = (fp.pitch - motion.delta.y * k).clamp(-1.54, 1.54);
        }
        tf.rotation = Quat::from_rotation_y(fp.yaw);
        for child in children.iter() {
            if let Ok(mut cam) = cams.get_mut(child) {
                cam.rotation = Quat::from_rotation_x(fp.pitch);
                cam.translation = Vec3::Y * fp.tuning.eye_height;
            }
        }
    }
}

/// Hold the player in the air until the terrain under them has meshed, then
/// drop them onto the surface.
fn place_on_ground(terrain: Res<Terrain>, mut players: Query<(&mut FirstPerson, &mut Transform)>) {
    for (mut fp, mut tf) in &mut players {
        if fp.placed {
            continue;
        }
        let top = Vec3::new(tf.translation.x, 400.0, tf.translation.z);
        let below = terrain.chunk_at(tf.translation.with_y(0.0));
        if !terrain.colliders.keys().any(|c| c.x == below.x && c.z == below.z) {
            continue;
        }
        if let Some(hit) = terrain.raycast(top, Vec3::NEG_Y, 800.0) {
            tf.translation = hit.point + Vec3::Y * 0.2;
            fp.placed = true;
        }
    }
}

fn toggle_fly(keys: Res<ButtonInput<KeyCode>>, mut players: Query<&mut FirstPerson>) {
    if keys.just_pressed(KeyCode::KeyF) {
        for mut fp in &mut players {
            fp.flying = !fp.flying;
            fp.velocity = Vec3::ZERO;
        }
    }
}

fn walk(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    terrain: Res<Terrain>,
    mut players: Query<(&mut FirstPerson, &mut Transform)>,
    mut contacts: Local<Vec<Contact>>,
) {
    let dt = time.delta_secs().min(0.05);
    let axis = |pos: KeyCode, neg: KeyCode| keys.pressed(pos) as i32 as f32 - keys.pressed(neg) as i32 as f32;
    let input = Vec2::new(axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::KeyW, KeyCode::KeyS));
    let sprint = keys.pressed(KeyCode::ShiftLeft);

    for (mut fp, mut tf) in &mut players {
        if !fp.placed {
            continue;
        }
        let t = fp.tuning.clone();

        if fp.flying {
            let look = fp.look_dir();
            let right = Quat::from_rotation_y(fp.yaw) * Vec3::X;
            let up = axis(KeyCode::Space, KeyCode::ControlLeft);
            let dir = (look * input.y + right * input.x + Vec3::Y * up).normalize_or_zero();
            tf.translation += dir * t.fly_speed * if sprint { 3.0 } else { 1.0 } * dt;
            continue;
        }

        let mut feet = tf.translation;
        step_walking(&mut fp, &mut feet, input, keys.just_pressed(KeyCode::Space), sprint, dt, &terrain, &mut contacts);
        tf.translation = feet;

        // Fell out of the world (e.g. dug through the bottom): try again.
        if tf.translation.y < -500.0 {
            fp.placed = false;
            fp.velocity = Vec3::ZERO;
        }
    }
}

/// One frame of walking physics (no input devices, no ECS: testable).
#[allow(clippy::too_many_arguments)]
pub fn step_walking(
    fp: &mut FirstPerson,
    feet: &mut Vec3,
    input: Vec2,
    jump: bool,
    sprint: bool,
    dt: f32,
    terrain: &Terrain,
    contacts: &mut Vec<Contact>,
) {
    let t = fp.tuning.clone();
    unstick(terrain, feet, fp);
    // Horizontal: accelerate toward the wished velocity.
    let rot = Quat::from_rotation_y(fp.yaw);
    let wish_dir = (rot * Vec3::new(input.x, 0.0, -input.y)).normalize_or_zero();
    let wish = wish_dir * if sprint { t.sprint_speed } else { t.walk_speed };
    let accel = if fp.grounded { t.ground_accel } else { t.air_accel };
    let horiz = fp.velocity.xz().lerp(wish.xz(), (accel * dt).min(1.0));
    fp.velocity.x = horiz.x;
    fp.velocity.z = horiz.y;

    // Vertical.
    if fp.grounded && jump {
        fp.velocity.y = t.jump_speed;
        fp.grounded = false;
    }
    fp.velocity.y -= t.gravity * dt;

    // Move in substeps no longer than half the radius, so we can't tunnel.
    let was_grounded = fp.grounded;
    fp.grounded = false;
    let travel = fp.velocity * dt;
    let steps = (travel.length() / (t.radius * 0.5)).ceil().max(1.0) as usize;
    for _ in 0..steps {
        *feet += fp.velocity * dt / steps as f32;
        resolve(terrain, feet, fp, contacts);
    }

    // Stick to the ground when walking down slopes instead of hopping off.
    if was_grounded && !fp.grounded && fp.velocity.y <= 0.0 {
        let saved = *feet;
        feet.y -= 0.4;
        resolve(terrain, feet, fp, contacts);
        if !fp.grounded {
            *feet = saved;
        }
    }
}

/// Triangle collision only pushes outward from surfaces the capsule touches
/// from the front. If an edit buries the capsule's core inside solid ground,
/// nothing would push back (and the player falls through), so lift them to
/// the first spot above where their whole body fits.
fn unstick(terrain: &Terrain, feet: &mut Vec3, fp: &mut FirstPerson) {
    let (r, h) = (fp.tuning.radius, fp.tuning.height);
    let buried = |f: Vec3| terrain.density(f + Vec3::Y * r) > 0.0 || terrain.density(f + Vec3::Y * (h - r)) > 0.0;
    if !buried(*feet) {
        return;
    }
    let step = terrain.voxel_size() * 0.25;
    let mut probe = *feet;
    for _ in 0..(16.0 / step) as usize {
        probe.y += step;
        if !buried(probe) {
            *feet = probe;
            fp.velocity.y = fp.velocity.y.max(0.0);
            return;
        }
    }
}

/// Push the capsule out of the terrain, deepest contact first.
fn resolve(terrain: &Terrain, feet: &mut Vec3, fp: &mut FirstPerson, contacts: &mut Vec<Contact>) {
    let t = &fp.tuning;
    let (r, h, walkable) = (t.radius, t.height, t.walkable);
    for _ in 0..6 {
        let a = *feet + Vec3::Y * r;
        let b = *feet + Vec3::Y * (h - r);
        terrain.capsule_contacts(a, b, r, contacts);
        let Some(c) = contacts.iter().max_by(|x, y| x.depth.total_cmp(&y.depth)) else { break };
        if c.depth < 1e-4 {
            break;
        }
        if c.normal.y > walkable {
            // Floor: push straight up so slopes don't slide us sideways.
            feet.y += c.depth / c.normal.y;
            fp.grounded = true;
            fp.velocity.y = fp.velocity.y.max(0.0);
        } else {
            *feet += c.normal * c.depth;
            let into = fp.velocity.dot(c.normal);
            if into < 0.0 {
                fp.velocity -= c.normal * into;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::field::{CHUNK, chunk_origin};
    use crate::generate::Flat;
    use crate::mesher::MeshSettings;
    use crate::palette::Palette;
    use crate::query::{Brush, Shape};

    const GROUND: f32 = 10.5;

    fn flat_world() -> (Terrain, Palette) {
        let palette = Palette::default();
        let mut terrain = Terrain::new(Arc::new(Flat { height: GROUND }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        (terrain, palette)
    }

    fn run(fp: &mut FirstPerson, feet: &mut Vec3, terrain: &Terrain, input: Vec2, frames: usize) {
        let mut contacts = Vec::new();
        for _ in 0..frames {
            step_walking(fp, feet, input, false, false, 1.0 / 60.0, terrain, &mut contacts);
        }
    }

    #[test]
    fn lands_and_walks_on_flat_ground() {
        let (terrain, _) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, 16.0, 8.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 120);
        assert!(fp.grounded, "should be standing");
        assert!((feet.y - GROUND).abs() < 0.05, "feet at {feet}");

        // Walk "forward" (-z at yaw 0) across the chunk border at z = 0.
        run(&mut fp, &mut feet, &terrain, Vec2::Y, 180);
        assert!(feet.z < -5.0, "should have walked forward, at {feet}");
        assert!((feet.y - GROUND).abs() < 0.05, "stayed on the ground, at {feet}");
    }

    #[test]
    fn digging_at_a_chunk_corner_keeps_borders_in_sync_and_drops_the_player() {
        let (mut terrain, palette) = flat_world();
        assert!(terrain.sculpt(Shape::Sphere { center: Vec3::new(0.0, GROUND, 0.0), radius: 2.5 }, Brush::Remove));
        let dirty: Vec<_> = terrain.dirty_chunks().collect();
        assert!(dirty.len() >= 4, "corner dig touches several chunks: {dirty:?}");
        for c in dirty {
            terrain.remesh_now(c, &palette);
        }

        // Every sample on the x = 0 plane must match between the two chunks sharing it.
        for y in 0..CHUNK {
            for z in -CHUNK..0 {
                let g = IVec3::new(0, y, z);
                let left = IVec3::new(-1, 0, -1);
                let right = IVec3::new(0, 0, -1);
                let a = terrain.chunks[&left].data.get(g - chunk_origin(left));
                let b = terrain.chunks[&right].data.get(g - chunk_origin(right));
                assert_eq!(a, b, "border mismatch at {g}");
            }
        }

        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(0.0, 12.0, 0.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 120);
        assert!(feet.y < GROUND - 1.0, "should fall into the pit, at {feet}");
        assert!(feet.y > GROUND - 3.5, "but not through its floor, at {feet}");
    }

    #[test]
    fn burying_the_player_lifts_them_out_instead_of_dropping_them() {
        let (mut terrain, palette) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, GROUND, -8.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 30);
        // A cube swallowing the whole player.
        let cube = Shape::Box { center: feet + Vec3::Y, half: Vec3::splat(1.5), rotation: Quat::IDENTITY };
        assert!(terrain.sculpt(cube, Brush::Add(crate::palette::mat::STONE)));
        for c in terrain.dirty_chunks().collect::<Vec<_>>() {
            terrain.remesh_now(c, &palette);
        }
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 60);
        assert!(feet.y > GROUND + 2.4, "should stand on top of the cube, at {feet}");
        assert!(fp.grounded);
    }

    #[test]
    fn cube_faces_the_viewer() {
        let cube = Shape::cube_facing(Vec3::ZERO, 2.0, Vec3::new(5.0, 3.0, 5.0));
        // The face toward the viewer is flat: its center is exactly 1 m out along the 45° diagonal.
        let toward = Vec3::new(1.0, 0.0, 1.0).normalize();
        assert!(cube.distance(toward * 1.0).abs() < 1e-4);
        // ...while a corner, not a face, points along +x.
        assert!(cube.distance(Vec3::X * 1.0) < -0.2);
    }
}
