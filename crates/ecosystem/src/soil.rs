//! Soil from life (Ground R14): each Year `litter_to_humus` of the Litter
//! becomes Humus beneath it, and `humus_to_topsoil` of the Humus becomes
//! Topsoil beneath that. Volume is kept, so the ground doesn't move; an old
//! forest floor ends up a dark Humus layer over deep Topsoil.
//!
//! Rates are per Year and compound over a longer Step (epochs R5).

use crate::ground::{Ground, Kind, Stack};
use crate::tuning::Tuning;

/// Turn `rate` per Year of every `from` Layer into `to` beneath it.
fn convert(s: &mut Stack, from: Kind, to: Kind, share: f32) {
    let mut i = 0;
    while i < s.n as usize {
        if s.kind[i] == from as u8 {
            let moved = s.thick[i] * share;
            s.thick[i] -= moved;
            let before = s.n;
            s.insert_below(i, to, moved);
            if s.n > before {
                i += 1;
            }
        }
        i += 1;
    }
}

/// `years` of soil building on every Column. Returns the Columns whose top
/// Layer changed kind (they look different now).
pub fn build(g: &mut Ground, tuning: &Tuning, years: f32) -> Vec<usize> {
    let gr = &tuning.greening;
    let to_humus = 1.0 - (1.0 - gr.litter_to_humus.clamp(0.0, 1.0)).powf(years);
    let to_topsoil = 1.0 - (1.0 - gr.humus_to_topsoil.clamp(0.0, 1.0)).powf(years);
    let min_layer = tuning.shaping.min_layer;
    let mut changed = Vec::new();
    for c in 0..g.len() {
        let s = &mut g.stack[c];
        if s.n == 0 {
            continue;
        }
        let has = |s: &Stack, k: Kind| s.kind[..s.n as usize].contains(&(k as u8));
        if !has(s, Kind::Litter) && !has(s, Kind::Humus) {
            continue;
        }
        let top = s.top();
        // Humus first, so this Year's new Humus waits a Year.
        convert(s, Kind::Humus, Kind::Topsoil, to_topsoil);
        convert(s, Kind::Litter, Kind::Humus, to_humus);
        let to_bedrock = s.tidy(min_layer);
        g.bedrock[c] += to_bedrock;
        if g.stack[c].top() != top {
            changed.push(c);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};

    #[test]
    fn litter_becomes_a_humus_layer_over_fifty_years_and_the_ground_stays_put() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 16.0;
        let mut g = landform(&t, 1, -100.0, &|_, _| (10.0, Surface::Soil));
        let c = g.index(3, 3);
        g.stack[c].push(Kind::Litter, 0.2);
        g.restack(c);
        let h = g.height[c];
        for _ in 0..50 {
            build(&mut g, &t, 1.0);
        }
        g.restack(c);
        let s = g.stack[c];
        // Some has gone on into Topsoil (humus_to_topsoil).
        assert!(s.amount(Kind::Humus) > 0.05, "humus {}", s.amount(Kind::Humus));
        assert!(s.amount(Kind::Litter) < t.shaping.min_layer);
        assert_eq!(s.top(), Kind::Humus);
        assert!((g.height[c] - h).abs() < 1e-4);
    }
}
