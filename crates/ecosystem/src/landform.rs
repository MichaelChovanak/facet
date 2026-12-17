//! The Landform Epoch (epochs R1, 1): fill every Column from a terrain
//! generator in one pass (Ground R2).
//!
//! The generator is a function of world (x, z) giving the surface height
//! and what the surface is (facet passes `Hills`): the simulation doesn't
//! depend on facet. Each Column gets Bedrock up to the height minus a
//! starting soil depth that thins with Slope (`soil_depth_flat`, to 0 at
//! `soil_slope_limit`); the soil is Subsoil under Topsoil, Sand on beaches,
//! Snow above `snow_line`.

use noise::{NoiseFn, Perlin};

use crate::ground::{Ground, Kind};
use crate::tuning::Tuning;

/// What a terrain generator says a surface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Soil,
    Beach,
}

/// Fill a new Ground from `terrain(x, z) -> (height, surface)`.
pub fn landform(tuning: &Tuning, seed: u32, sea_level: f32, terrain: &(dyn Fn(f32, f32) -> (f32, Surface) + Sync)) -> Ground {
    let mut g = Ground::new(tuning, sea_level);
    let lf = &tuning.landform;
    let mut surface = vec![Surface::Soil; g.len()];
    for i in 0..g.len() {
        let (x, z) = g.world(i);
        let (h, s) = terrain(x, z);
        g.height[i] = h;
        surface[i] = s;
    }
    let limit = lf.soil_slope_limit.to_radians().tan();
    for i in 0..g.len() {
        let h = g.height[i];
        let slope = g.slope(i);
        let depth = lf.soil_depth_flat * (1.0 - slope.atan() / limit.atan()).max(0.0);
        g.bedrock[i] = h - depth;
        let stack = &mut g.stack[i];
        if h > lf.snow_line {
            stack.push(Kind::Snow, depth);
        } else if surface[i] == Surface::Beach {
            stack.push(Kind::Sand, depth);
        } else {
            stack.push(Kind::Subsoil, depth * (1.0 - lf.topsoil_share));
            stack.push(Kind::Topsoil, depth * lf.topsoil_share);
        }
        let to_bedrock = g.stack[i].tidy(tuning.shaping.min_layer);
        g.bedrock[i] += to_bedrock;
        g.restack(i);
        g.level[i] = g.height[i];
    }
    // Rain: a smooth field one feature across the map, so it has a wet
    // side and a dry side (Ground R5).
    let rain = Perlin::new(seed.wrapping_add(7001));
    let size = tuning.landform.living_map_size as f64;
    for i in 0..g.len() {
        let (x, z) = g.world(i);
        let v = rain.get([x as f64 / size + 0.31, z as f64 / size + 0.17]) as f32;
        g.rain[i] = (tuning.shaping.rain_mean + tuning.shaping.rain_spread * (v * 2.0).clamp(-1.0, 1.0)).max(0.0);
    }
    crate::light::warmth(&mut g, tuning, seed);
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Tuning {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 64.0;
        t
    }

    #[test]
    fn flat_ground_gets_the_full_soil_depth_as_subsoil_under_topsoil() {
        let t = small();
        let g = landform(&t, 1, 0.0, &|_, _| (10.0, Surface::Soil));
        let i = g.index(10, 10);
        assert!((g.soil_depth(i) - t.landform.soil_depth_flat).abs() < 1e-4);
        assert_eq!(g.stack[i].top(), Kind::Topsoil);
        assert_eq!(g.stack[i].kind_at_depth(t.landform.soil_depth_flat * 0.9), Kind::Subsoil);
        assert!((g.height[i] - 10.0).abs() < 1e-4);
    }

    #[test]
    fn steep_slopes_start_as_bare_rock_and_peaks_as_snow() {
        let t = small();
        let g = landform(&t, 1, 0.0, &|x, _| (x * 2.0, Surface::Soil));
        let i = g.index(10, 10);
        assert_eq!(g.soil_depth(i), 0.0);
        let g = landform(&t, 1, 0.0, &|_, _| (t.landform.snow_line + 5.0, Surface::Soil));
        assert_eq!(g.stack[g.index(5, 5)].top(), Kind::Snow);
    }

    #[test]
    fn the_rain_has_a_wet_side_and_a_dry_side() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 512.0;
        let g = landform(&t, 3, 0.0, &|_, _| (10.0, Surface::Soil));
        let (lo, hi) = g.rain.iter().fold((f32::MAX, f32::MIN), |(a, b), &r| (a.min(r), b.max(r)));
        assert!(hi - lo > t.shaping.rain_spread * 0.5, "rain from {lo} to {hi}");
    }
}
