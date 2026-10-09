//! Slash marks: tapered gouges carved into whatever surface a strike hits.
//! Used with `Brush::Remove` via `Shape::Slash`; a slash's continuous
//! groove is chained from `Groove` stretches (`Shape::Groove`).
//!
//! Every mark lives in a local frame laid on the struck surface:
//!   x = along the swing, y = out of the surface, z = across the swing.
//! Each stroke is a curve in the x–z plane (lying on the surface) with an
//! elliptical cross-section: `width` across, `depth` into the surface. Strokes
//! taper to points at both ends, deepest and widest in the middle.

use bevy::math::{Quat, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlashKind {
    /// One long gash, bowed slightly like the arc of a blade.
    Sword,
    /// Parallel raking gouges.
    Claws { count: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slash {
    pub kind: SlashKind,
    /// Where the mark is centered (on the struck surface).
    pub origin: Vec3,
    /// Local frame → world (x along the swing, y = surface normal).
    pub rotation: Quat,
    /// Length of each stroke, end to end (meters).
    pub length: f32,
    /// Widest point of each stroke (meters).
    pub width: f32,
    /// Deepest point of each stroke (meters).
    pub depth: f32,
}

impl Slash {
    /// A mark on a surface at `point` with outward `normal`, swung along
    /// `swing` (projected onto the surface). `size` scales everything; 1.0
    /// gives a sword gash about 3 m long.
    pub fn new(kind: SlashKind, point: Vec3, normal: Vec3, swing: Vec3, size: f32) -> Self {
        let y = normal.normalize_or(Vec3::Y);
        let mut x = (swing - y * swing.dot(y)).normalize_or_zero();
        if x == Vec3::ZERO {
            x = y.any_orthonormal_vector();
        }
        let z = x.cross(y);
        let rotation = Quat::from_mat3(&bevy::math::Mat3::from_cols(x, y, z));
        let (length, width, depth) = match kind {
            SlashKind::Sword => (3.0 * size, 0.75 * size, 0.7 * size),
            SlashKind::Claws { .. } => (2.2 * size, 0.55 * size, 0.55 * size),
        };
        Self { kind, origin: point, rotation, length, width, depth }
    }

    /// Distance between neighbouring claw strokes.
    fn claw_spacing(&self) -> f32 {
        self.width * 1.6
    }

    pub fn bound_radius(&self) -> f32 {
        let spread = match self.kind {
            SlashKind::Sword => self.length * 0.15,
            SlashKind::Claws { count } => self.claw_spacing() * (count.max(1) - 1) as f32 * 0.5,
        };
        (self.length * 0.5).hypot(spread) + self.width.max(self.depth)
    }

    /// Approximate signed distance (negative inside the cut).
    pub fn distance(&self, p: Vec3) -> f32 {
        let q = self.rotation.inverse() * (p - self.origin);
        match self.kind {
            SlashKind::Sword => {
                // A shallow circular arc: chord along x, bowing toward +z.
                let half = self.length * 0.5;
                let sag = self.length * 0.12;
                let r = (half * half + sag * sag) / (2.0 * sag);
                let cz = sag - r;
                let reach = (half / r).asin();
                let phi = q.x.atan2(q.z - cz).clamp(-reach, reach);
                let on = Vec3::new(r * phi.sin(), 0.0, cz + r * phi.cos());
                self.stroke(q - on, (phi + reach) / (2.0 * reach))
            }
            SlashKind::Claws { count } => {
                let n = count.max(1);
                let half = self.length * 0.5;
                let t = ((q.x + half) / self.length).clamp(0.0, 1.0);
                let x = t * self.length - half;
                (0..n)
                    .map(|i| {
                        let z = (i as f32 - (n - 1) as f32 * 0.5) * self.claw_spacing();
                        // Claws drag a little diagonally, like a raking swipe.
                        let z = z + (t - 0.5) * self.width * 0.6;
                        self.stroke(q - Vec3::new(x, 0.0, z), t)
                    })
                    .fold(f32::MAX, f32::min)
            }
        }
    }

    /// Distance from a stroke whose centerline point is at `d` offset, at
    /// position `t` (0..1) along the stroke.
    fn stroke(&self, d: Vec3, t: f32) -> f32 {
        // Pointed ends, full size in the middle.
        let taper = (std::f32::consts::PI * t).sin().max(0.0).powf(0.7);
        let w = (self.width * 0.5 * taper).max(1e-3);
        let dep = (self.depth * taper).max(1e-3);
        // Elliptical cross-section: squash depth to width, measure, rescale.
        let e = Vec3::new(d.x, d.y * w / dep, d.z);
        (e.length() - w) * (dep / w).min(1.0)
    }
}

/// One stretch of the groove a slash ploughs along a surface: from `a` to
/// `b` (both on the surface), `normal` out of it. The slash's force drives
/// in along `into` (its flight, pointing into the surface), so the groove
/// is cut in that direction: straight down when struck from above, a long
/// shallow scoop when struck at a glancing angle, its entry face toward
/// where the force came from. Its cross-section is half an ellipse (only
/// the side the force went into), whose half-width and depth change evenly
/// from end to end (so stretches chain into a groove that swells and
/// tapers).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Groove {
    pub a: Vec3,
    pub b: Vec3,
    pub normal: Vec3,
    pub into: Vec3,
    /// Half-width at `a`, at `b`.
    pub half_width: [f32; 2],
    /// Depth at `a`, at `b`.
    pub depth: [f32; 2],
}

impl Groove {
    pub fn center(&self) -> Vec3 {
        (self.a + self.b) * 0.5
    }

    pub fn bound_radius(&self) -> f32 {
        let size = self.half_width[0].max(self.half_width[1]).max(self.depth[0]).max(self.depth[1]);
        self.a.distance(self.b) * 0.5 + size
    }

    /// Approximate signed distance (negative inside the cut).
    pub fn distance(&self, p: Vec3) -> f32 {
        let ab = self.b - self.a;
        let t = ((p - self.a).dot(ab) / ab.length_squared().max(1e-8)).clamp(0.0, 1.0);
        let w = (self.half_width[0] + (self.half_width[1] - self.half_width[0]) * t).max(1e-3);
        let dep = (self.depth[0] + (self.depth[1] - self.depth[0]) * t).max(1e-3);
        let d = p - (self.a + ab * t);
        // The cross-section's frame: along the groove, the drive (the
        // force's flight square to the groove), and across.
        let along = ab.normalize_or(self.normal.any_orthonormal_vector());
        let drive = (self.into - along * self.into.dot(along)).normalize_or(-self.normal);
        let across = along.cross(drive);
        let (x, u, v) = (d.dot(along), d.dot(drive), d.dot(across));
        // Elliptical cross-section: squash depth to width, measure, rescale.
        let e = (x * x + v * v + (u * w / dep).powi(2)).sqrt();
        let ellipse = (e - w) * (dep / w).min(1.0);
        // Only the half the force drove into.
        ellipse.max(-u)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_cuts_into_the_surface_at_its_middle_and_not_past_its_ends() {
        let s = Slash::new(SlashKind::Sword, Vec3::ZERO, Vec3::Y, Vec3::X, 1.0);
        // Just under the surface at the middle of the stroke (the arc bows to +z).
        let mid = Vec3::new(0.0, -0.2, s.length * 0.12);
        assert!(s.distance(mid) < 0.0, "middle of the gash should be cut");
        // Beyond the stroke's ends: untouched.
        assert!(s.distance(Vec3::new(s.length, -0.1, 0.0)) > 0.0);
        // Deeper than the gash: untouched.
        assert!(s.distance(Vec3::new(0.0, -s.depth - 0.3, s.length * 0.12)) > 0.0);
    }

    #[test]
    fn a_glancing_groove_scoops_forward_along_the_force_not_straight_down() {
        // A groove along x, the force flying in low toward -z.
        let into = Vec3::new(0.0, -0.3, -1.0).normalize();
        let g = Groove { a: Vec3::new(-1.0, 0.0, 0.0), b: Vec3::new(1.0, 0.0, 0.0), normal: Vec3::Y, into, half_width: [0.3; 2], depth: [1.0; 2] };
        assert!(g.distance(Vec3::new(0.0, -0.1, -0.6)) < 0.0, "scoops on ahead, just under the surface");
        assert!(g.distance(Vec3::new(0.0, -0.1, 0.6)) > 0.0, "cut back the way the force came");
        assert!(g.distance(Vec3::new(0.0, -0.6, 0.0)) > 0.0, "dug straight down");
        // Struck from straight above, the same groove goes down.
        let down = Groove { into: Vec3::NEG_Y, ..g };
        assert!(down.distance(Vec3::new(0.0, -0.6, 0.0)) < 0.0);
    }

    #[test]
    fn claws_leave_separate_gouges() {
        let s = Slash::new(SlashKind::Claws { count: 3 }, Vec3::ZERO, Vec3::Y, Vec3::X, 1.0);
        let gap = s.claw_spacing() * 0.5;
        assert!(s.distance(Vec3::new(0.0, -0.1, 0.0)) < 0.0, "middle claw cuts");
        assert!(s.distance(Vec3::new(0.0, -0.1, gap)) > 0.0, "ridge left between claws");
    }
}
