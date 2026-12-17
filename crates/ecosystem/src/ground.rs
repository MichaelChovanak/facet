//! The Ground: a square grid of Columns over the Living map (Ground R1).
//!
//! A Column is the top of its Bedrock plus a short stack of loose Layers
//! above it (Subsoil, Topsoil, Humus, Litter, Sand, Gravel, Snow), bottom
//! to top. The top of the stack is the ground height, kept in `height` so
//! the passes that only read heights don't walk stacks. Every other field
//! (water, Flow, Moisture, Light, Warmth, Cover, Shade) is one value per
//! Column in its own array, indexed `x + z * n`.
//!
//! Columns are nodes: Column (x, z) sits at world (`origin + x * cell`,
//! `origin + z * cell`), and a field between nodes is read by bilinear
//! interpolation (Ground R19, [`Ground::sample`]).

use crate::tuning::Tuning;

/// A Layer's kind (Ground R1, R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    Bedrock = 0,
    Subsoil,
    Topsoil,
    Humus,
    Litter,
    Sand,
    Gravel,
    Snow,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Bedrock, Kind::Subsoil, Kind::Topsoil, Kind::Humus, Kind::Litter, Kind::Sand, Kind::Gravel, Kind::Snow];

    pub fn from_u8(v: u8) -> Kind {
        Self::ALL.get(v as usize).copied().unwrap_or(Kind::Bedrock)
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Bedrock => "Bedrock",
            Kind::Subsoil => "Subsoil",
            Kind::Topsoil => "Topsoil",
            Kind::Humus => "Humus",
            Kind::Litter => "Litter",
            Kind::Sand => "Sand",
            Kind::Gravel => "Gravel",
            Kind::Snow => "Snow",
        }
    }
}

/// Litter or Humus thinner than this (m) is only a trace and merges like a
/// thin Layer (the exemption of decisions O41 is for real floors).
pub const ORGANIC_TRACE: f32 = 1e-4;

/// Most loose Layers a Column keeps; one more is merged into its neighbour.
pub const MAX_LAYERS: usize = 6;

/// The loose Layers of one Column, bottom to top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stack {
    pub n: u8,
    pub kind: [u8; MAX_LAYERS],
    pub thick: [f32; MAX_LAYERS],
}

impl Stack {
    pub fn total(&self) -> f32 {
        self.thick[..self.n as usize].iter().sum()
    }

    pub fn layers(&self) -> impl DoubleEndedIterator<Item = (Kind, f32)> + '_ {
        (0..self.n as usize).map(|i| (Kind::from_u8(self.kind[i]), self.thick[i]))
    }

    pub fn top(&self) -> Kind {
        if self.n == 0 { Kind::Bedrock } else { Kind::from_u8(self.kind[self.n as usize - 1]) }
    }

    /// Put `thick` m of `kind` on top.
    pub fn push(&mut self, kind: Kind, thick: f32) {
        if thick <= 0.0 {
            return;
        }
        let n = self.n as usize;
        if n > 0 && self.kind[n - 1] == kind as u8 {
            self.thick[n - 1] += thick;
            return;
        }
        if n == MAX_LAYERS {
            // Full: the bottom two loose Layers become one (the lower kind).
            self.thick[0] += self.thick[1];
            self.kind.copy_within(2.., 1);
            self.thick.copy_within(2.., 1);
            self.n -= 1;
        }
        let n = self.n as usize;
        self.kind[n] = kind as u8;
        self.thick[n] = thick;
        self.n += 1;
    }

    /// Insert `thick` m of `kind` directly below Layer `i` (merging with the
    /// Layer under it if that is the same kind).
    pub fn insert_below(&mut self, i: usize, kind: Kind, thick: f32) {
        if thick <= 0.0 {
            return;
        }
        if i > 0 && self.kind[i - 1] == kind as u8 {
            self.thick[i - 1] += thick;
            return;
        }
        if self.n as usize == MAX_LAYERS {
            // No room: it joins the Layer it was to go under.
            self.thick[i] += thick;
            return;
        }
        let n = self.n as usize;
        self.kind.copy_within(i..n, i + 1);
        self.thick.copy_within(i..n, i + 1);
        self.kind[i] = kind as u8;
        self.thick[i] = thick;
        self.n += 1;
    }

    /// Take up to `amount` m off the top (loose Layers only), calling
    /// `taken(kind, thick)` for each Layer it cuts into, top first.
    pub fn take(&mut self, mut amount: f32, mut taken: impl FnMut(Kind, f32)) -> f32 {
        let mut total = 0.0;
        while amount > 0.0 && self.n > 0 {
            let i = self.n as usize - 1;
            let t = self.thick[i].min(amount);
            taken(Kind::from_u8(self.kind[i]), t);
            self.thick[i] -= t;
            amount -= t;
            total += t;
            if self.thick[i] <= 0.0 {
                self.n -= 1;
            }
        }
        total
    }

    /// Merge Layers thinner than `min_layer` into the Layer below (the
    /// bottom one into Bedrock, returned), and neighbours of one kind.
    /// Litter and Humus are never merged for being thin (decisions O41).
    pub fn tidy(&mut self, min_layer: f32) -> f32 {
        let mut to_bedrock = 0.0;
        let mut i = 0;
        while i < self.n as usize {
            let n = self.n as usize;
            // Litter and Humus are kept however thin (decisions O41): a
            // forest floor builds from a few mm a Year.
            let organic = self.kind[i] == Kind::Litter as u8 || self.kind[i] == Kind::Humus as u8;
            let thin = self.thick[i] < if organic { ORGANIC_TRACE } else { min_layer };
            let same = i > 0 && self.kind[i] == self.kind[i - 1];
            if thin || same {
                if i == 0 {
                    to_bedrock += self.thick[0];
                } else {
                    self.thick[i - 1] += self.thick[i];
                }
                self.kind.copy_within(i + 1..n, i);
                self.thick.copy_within(i + 1..n, i);
                self.n -= 1;
                // Look again at the Layer that slid down into this slot
                // (and at the one below, which may now match it).
                i = i.saturating_sub(1);
            } else {
                i += 1;
            }
        }
        to_bedrock
    }

    /// The kind at `depth` m below the top (Bedrock below the stack).
    pub fn kind_at_depth(&self, depth: f32) -> Kind {
        let mut d = depth;
        for i in (0..self.n as usize).rev() {
            if d < self.thick[i] {
                return Kind::from_u8(self.kind[i]);
            }
            d -= self.thick[i];
        }
        Kind::Bedrock
    }

    /// Thickness of `kind` in the stack.
    pub fn amount(&self, kind: Kind) -> f32 {
        self.layers().filter(|(k, _)| *k == kind).map(|(_, t)| t).sum()
    }
}

/// What water a Column holds above ground (Ground R7, R8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum WaterKind {
    #[default]
    None = 0,
    Stream,
    River,
    Lake,
    Sea,
}

impl WaterKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Stream,
            2 => Self::River,
            3 => Self::Lake,
            4 => Self::Sea,
            _ => Self::None,
        }
    }

    /// Running or standing water a plant on the bank feels (Ground R9).
    pub fn is_water(self) -> bool {
        matches!(self, Self::River | Self::Lake | Self::Sea)
    }
}

#[derive(Clone)]
pub struct Ground {
    /// Columns per side.
    pub n: usize,
    /// Column spacing (m).
    pub cell: f32,
    /// World x and z of Column (0, 0).
    pub origin: f32,
    pub sea_level: f32,
    /// Top of the Bedrock (m).
    pub bedrock: Vec<f32>,
    pub stack: Vec<Stack>,
    /// Ground height (m): `bedrock + stack.total()`.
    pub height: Vec<f32>,
    /// Water stored in the soil (m).
    pub water: Vec<f32>,
    /// Flow through the Column (m3 per Year).
    pub flow: Vec<f32>,
    /// Water surface height where there is surface water, else the ground.
    pub level: Vec<f32>,
    pub water_kind: Vec<WaterKind>,
    /// Rain (m per Year), fixed per Column (Ground R5).
    pub rain: Vec<f32>,
    pub moisture: Vec<f32>,
    pub light: Vec<f32>,
    pub warmth: Vec<f32>,
    pub cover: Vec<f32>,
    pub shade: Vec<f32>,
}

impl Ground {
    /// An empty Ground (all Bedrock at 0) of the tuned size.
    pub fn new(tuning: &Tuning, sea_level: f32) -> Self {
        let cell = tuning.landform.cell_size;
        let n = (tuning.landform.living_map_size / cell).round().max(2.0) as usize;
        let len = n * n;
        Self {
            n,
            cell,
            origin: -(n as f32 * cell) * 0.5,
            sea_level,
            bedrock: vec![0.0; len],
            stack: vec![Stack::default(); len],
            height: vec![0.0; len],
            water: vec![0.0; len],
            flow: vec![0.0; len],
            level: vec![0.0; len],
            water_kind: vec![WaterKind::None; len],
            rain: vec![0.0; len],
            moisture: vec![0.0; len],
            light: vec![1.0; len],
            warmth: vec![0.0; len],
            cover: vec![0.0; len],
            shade: vec![0.0; len],
        }
    }

    pub fn len(&self) -> usize {
        self.n * self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn index(&self, x: usize, z: usize) -> usize {
        x + z * self.n
    }

    pub fn xz(&self, i: usize) -> (usize, usize) {
        (i % self.n, i / self.n)
    }

    /// World position (x, z) of Column `i`.
    pub fn world(&self, i: usize) -> (f32, f32) {
        let (x, z) = self.xz(i);
        (self.origin + x as f32 * self.cell, self.origin + z as f32 * self.cell)
    }

    /// The world extent the map covers: [min, max] on both axes.
    pub fn extent(&self) -> (f32, f32) {
        (self.origin, self.origin + (self.n - 1) as f32 * self.cell)
    }

    pub fn is_edge(&self, i: usize) -> bool {
        let (x, z) = self.xz(i);
        x == 0 || z == 0 || x == self.n - 1 || z == self.n - 1
    }

    /// The Column nearest world (x, z), if it is on the map.
    pub fn column_at(&self, x: f32, z: f32) -> Option<usize> {
        let fx = ((x - self.origin) / self.cell).round();
        let fz = ((z - self.origin) / self.cell).round();
        if fx < 0.0 || fz < 0.0 || fx >= self.n as f32 || fz >= self.n as f32 {
            return None;
        }
        Some(self.index(fx as usize, fz as usize))
    }

    /// Bilinear read of a per-Column field at world (x, z), clamped to the
    /// map (Ground R19).
    pub fn sample(&self, field: &[f32], x: f32, z: f32) -> f32 {
        let max = (self.n - 1) as f32;
        let fx = ((x - self.origin) / self.cell).clamp(0.0, max);
        let fz = ((z - self.origin) / self.cell).clamp(0.0, max);
        let (x0, z0) = ((fx as usize).min(self.n - 2), (fz as usize).min(self.n - 2));
        let (tx, tz) = (fx - x0 as f32, fz - z0 as f32);
        let i = self.index(x0, z0);
        let a = field[i] + (field[i + 1] - field[i]) * tx;
        let b = field[i + self.n] + (field[i + self.n + 1] - field[i + self.n]) * tx;
        a + (b - a) * tz
    }

    /// Recompute `height[i]` from its Bedrock and stack.
    pub fn restack(&mut self, i: usize) {
        self.height[i] = self.bedrock[i] + self.stack[i].total();
    }

    /// Soil depth: loose material over the Bedrock (m).
    pub fn soil_depth(&self, i: usize) -> f32 {
        self.height[i] - self.bedrock[i]
    }

    /// Water the Column's Layers can hold (m), Ground R6.
    pub fn capacity(&self, i: usize, tuning: &Tuning) -> f32 {
        self.stack[i].layers().map(|(k, t)| t * tuning.shaping.layers.get(k).capacity).sum()
    }

    /// The 8 neighbours of Column `i` that are on the map, with their
    /// distance in cells (1 or sqrt 2).
    pub fn neighbours(&self, i: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let (x, z) = self.xz(i);
        NEIGHBOURS.iter().filter_map(move |&(dx, dz, d)| {
            let (nx, nz) = (x as isize + dx, z as isize + dz);
            if nx < 0 || nz < 0 || nx >= self.n as isize || nz >= self.n as isize {
                return None;
            }
            Some((nx as usize + nz as usize * self.n, d))
        })
    }

    /// Ground slope at Column `i` (rise over run), by central differences.
    pub fn slope(&self, i: usize) -> f32 {
        let (gx, gz) = self.gradient(&self.height, i);
        (gx * gx + gz * gz).sqrt()
    }

    /// d field / dx and d field / dz at Column `i`.
    pub fn gradient(&self, field: &[f32], i: usize) -> (f32, f32) {
        let (x, z) = self.xz(i);
        let at = |x: usize, z: usize| field[x + z * self.n];
        let (x0, x1) = (x.saturating_sub(1), (x + 1).min(self.n - 1));
        let (z0, z1) = (z.saturating_sub(1), (z + 1).min(self.n - 1));
        let gx = (at(x1, z) - at(x0, z)) / ((x1 - x0).max(1) as f32 * self.cell);
        let gz = (at(x, z1) - at(x, z0)) / ((z1 - z0).max(1) as f32 * self.cell);
        (gx, gz)
    }
}

/// (dx, dz, distance in cells) of the 8 neighbours.
pub const NEIGHBOURS: [(isize, isize, f32); 8] = [
    (1, 0, 1.0),
    (-1, 0, 1.0),
    (0, 1, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
    (-1, -1, std::f32::consts::SQRT_2),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushing_the_same_kind_thickens_the_top_layer() {
        let mut s = Stack::default();
        s.push(Kind::Topsoil, 0.5);
        s.push(Kind::Topsoil, 0.25);
        assert_eq!(s.n, 1);
        assert_eq!(s.total(), 0.75);
    }

    #[test]
    fn a_full_stack_merges_its_bottom_layers_and_keeps_its_height() {
        let mut s = Stack::default();
        for (i, k) in [Kind::Subsoil, Kind::Topsoil, Kind::Sand, Kind::Topsoil, Kind::Gravel, Kind::Humus, Kind::Litter].into_iter().enumerate() {
            s.push(k, 0.1 * (i + 1) as f32);
        }
        assert_eq!(s.n as usize, MAX_LAYERS);
        assert!((s.total() - 2.8).abs() < 1e-5);
        assert_eq!(s.top(), Kind::Litter);
    }

    #[test]
    fn taking_cuts_through_layers_top_first() {
        let mut s = Stack::default();
        s.push(Kind::Subsoil, 1.0);
        s.push(Kind::Topsoil, 0.3);
        let mut seen = Vec::new();
        let got = s.take(0.5, |k, t| seen.push((k, t)));
        assert!((got - 0.5).abs() < 1e-6);
        assert_eq!(seen[0], (Kind::Topsoil, 0.3));
        assert_eq!(s.top(), Kind::Subsoil);
    }

    #[test]
    fn thin_layers_merge_into_the_layer_below() {
        let mut s = Stack::default();
        s.push(Kind::Subsoil, 1.0);
        s.push(Kind::Sand, 0.01);
        s.push(Kind::Litter, 0.2);
        s.tidy(0.02);
        assert_eq!(s.n, 2);
        assert_eq!(s.kind_at_depth(0.1), Kind::Litter);
        assert!((s.amount(Kind::Subsoil) - 1.01).abs() < 1e-6);
    }

    #[test]
    fn a_thin_forest_floor_is_kept_but_a_trace_is_not() {
        let mut s = Stack::default();
        s.push(Kind::Topsoil, 1.0);
        s.push(Kind::Humus, 0.005);
        s.push(Kind::Litter, 0.003);
        s.tidy(0.02);
        assert_eq!(s.n, 3);
        s.thick[2] = ORGANIC_TRACE * 0.5;
        s.tidy(0.02);
        assert_eq!(s.top(), Kind::Humus);
    }

    #[test]
    fn sampling_between_columns_is_bilinear() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 8.0;
        t.landform.cell_size = 2.0;
        let mut g = Ground::new(&t, 0.0);
        for i in 0..g.len() {
            let (x, _) = g.world(i);
            g.height[i] = x;
        }
        let (lo, _) = g.extent();
        assert!((g.sample(&g.height, lo + 1.0, lo + 1.0) - (lo + 1.0)).abs() < 1e-5);
    }
}
