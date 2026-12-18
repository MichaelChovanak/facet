//! Light and Warmth (Ground R17, R18).
//!
//! Light (0..1) is a mix of direct sun and open sky: `light_direct_share`
//! of it is the sun on the slope (the cosine between the ground's normal
//! and `sun_direction`, nothing if the horizon toward the sun is above it),
//! the rest is how much sky the Column sees past its horizon in 8
//! directions out to `horizon_range`. Slopes facing away from the sun and
//! deep valleys are darker. It runs on all cores in bands of rows (each
//! Column is independent, so the result doesn't depend on the split).
//!
//! Warmth (°C, a yearly average) falls with height above the sea by
//! `lapse_rate` from `sea_warmth`, plus a smooth `warmth_noise`.

use noise::{NoiseFn, Perlin};

use crate::ground::{Ground, NEIGHBOURS};
use crate::tuning::Tuning;

/// The unit vector toward the sun (x, y, z); north is -Z.
pub fn sun(tuning: &Tuning) -> [f32; 3] {
    let az = tuning.present.sun_azimuth.to_radians();
    let el = tuning.present.sun_elevation.to_radians();
    // Azimuth clockwise from north (-Z): east is +X.
    [az.sin() * el.cos(), el.sin(), -az.cos() * el.cos()]
}

/// Recompute `light` for every Column (Ground R17).
pub fn light(g: &mut Ground, tuning: &Tuning) {
    let n = g.n;
    let p = &tuning.present;
    let s = sun(tuning);
    let steps = (p.horizon_range / g.cell).ceil().max(1.0) as isize;
    let sun_el = p.sun_elevation.to_radians().tan();
    let sun_xz = (s[0] * s[0] + s[2] * s[2]).sqrt().max(1e-6);
    let (sdx, sdz) = (s[0] / sun_xz, s[2] / sun_xz);
    let share = p.light_direct_share.clamp(0.0, 1.0);
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get()).min(16);
    let rows = n.div_ceil(threads);
    let g_ref = &*g;
    let mut light = vec![0.0f32; g.len()];
    std::thread::scope(|scope| {
        for (band, out) in light.chunks_mut(rows * n).enumerate() {
            scope.spawn(move || {
                for (k, l) in out.iter_mut().enumerate() {
                    let i = band * rows * n + k;
                    *l = light_at(g_ref, i, steps, s, (sdx, sdz), sun_el, share);
                }
            });
        }
    });
    g.light = light;
}

fn light_at(g: &Ground, i: usize, steps: isize, s: [f32; 3], (sdx, sdz): (f32, f32), sun_el: f32, share: f32) -> f32 {
    let n = g.n as isize;
    let (x, z) = g.xz(i);
    let (x, z) = (x as isize, z as isize);
    let h0 = g.height[i];
    let at = |x: isize, z: isize| -> Option<f32> { (x >= 0 && z >= 0 && x < n && z < n).then(|| g.height[(x + z * n) as usize]) };
    // Open sky: mean over 8 directions of 1 - sin(horizon angle).
    let mut sky = 0.0;
    for &(dx, dz, d) in &NEIGHBOURS {
        let mut best = 0.0f32;
        for k in 1..=steps {
            let Some(h) = at(x + dx * k, z + dz * k) else { break };
            best = best.max((h - h0) / (k as f32 * d * g.cell));
        }
        sky += 1.0 - best / (1.0 + best * best).sqrt();
    }
    sky /= 8.0;
    // Direct sun, unless the horizon toward it is higher than the sun.
    let mut shadow = false;
    for k in 1..=steps {
        let (fx, fz) = (x as f32 + sdx * k as f32, z as f32 + sdz * k as f32);
        let Some(h) = at(fx.round() as isize, fz.round() as isize) else { break };
        if (h - h0) / (k as f32 * g.cell) > sun_el {
            shadow = true;
            break;
        }
    }
    let (gx, gz) = g.gradient(&g.height, i);
    let norm = (gx * gx + 1.0 + gz * gz).sqrt();
    let cos = ((-gx * s[0] + s[1] - gz * s[2]) / norm).max(0.0);
    let direct = if shadow { 0.0 } else { cos };
    (share * direct + (1.0 - share) * sky).clamp(0.0, 1.0)
}

/// Recompute `warmth` for every Column (Ground R18).
pub fn warmth(g: &mut Ground, tuning: &Tuning, seed: u32) {
    let sh = &tuning.shaping;
    let noise = Perlin::new(seed.wrapping_add(7002));
    let scale = sh.warmth_noise_scale.max(1.0) as f64;
    for i in 0..g.len() {
        let (x, z) = g.world(i);
        let v = noise.get([x as f64 / scale, z as f64 / scale]) as f32;
        g.warmth[i] = sh.sea_warmth - sh.lapse_rate * (g.height[i] - g.sea_level).max(0.0) + sh.warmth_noise * v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};

    #[test]
    fn a_slope_facing_the_sun_is_brighter_than_one_facing_away() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        // A ridge along x at z = 0: its south face (+z) faces the sun.
        let mut g = landform(&t, 1, -100.0, &|_, z| (20.0 - z.abs() * 0.5, Surface::Soil));
        light(&mut g, &t);
        let south = g.column_at(0.0, 10.0).unwrap();
        let north = g.column_at(0.0, -10.0).unwrap();
        assert!(g.light[south] > g.light[north] + 0.1, "south {} north {}", g.light[south], g.light[north]);
    }

    #[test]
    fn a_deep_valley_floor_sees_less_sky_than_a_plain() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 128.0;
        let mut g = landform(&t, 1, -100.0, &|x, _| (if x.abs() < 4.0 { 0.0 } else { 30.0 }, Surface::Soil));
        let mut plain = landform(&t, 1, -100.0, &|_, _| (0.0, Surface::Soil));
        light(&mut g, &t);
        light(&mut plain, &t);
        let c = g.column_at(0.0, 0.0).unwrap();
        assert!(g.light[c] < plain.light[c] - 0.2);
    }

    #[test]
    fn peaks_are_colder_than_the_shore() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        let g = landform(&t, 1, 0.0, &|x, _| (x.max(0.0) * 30.0, Surface::Soil));
        let lo = g.column_at(-20.0, 0.0).unwrap();
        let hi = g.column_at(30.0, 0.0).unwrap();
        assert!(g.warmth[hi] < g.warmth[lo] - 2.0);
    }
}
