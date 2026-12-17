//! A small seeded random generator (SplitMix64): the same seed gives the
//! same numbers on every build and machine, which the World history needs
//! (same seed, same plants). Not for anything cryptographic.

#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    /// A generator for one purpose of one seed: `stream` keeps the uses of
    /// a seed (founders, a Year's seeds, names) apart.
    pub fn stream(seed: u32, stream: u64) -> Self {
        let mut r = Self::new(((seed as u64) << 32) ^ stream.wrapping_mul(0xd1b5_4a32_d192_ed03));
        r.next_u64();
        r
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform in 0..n (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (((self.next_u64() >> 32) * n as u64) >> 32) as usize
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    /// A standard normal deviate (Box-Muller).
    pub fn normal(&mut self) -> f32 {
        let u = self.f32().max(1e-7);
        let v = self.f32();
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }

    /// `x` rounded at random: 1.4 is 1, or 2 with chance 0.4 (flora R16).
    pub fn round(&mut self, x: f32) -> u32 {
        let x = x.max(0.0);
        let whole = x.floor();
        whole as u32 + self.chance(x - whole) as u32
    }

    /// A Poisson count with mean `mean` (small means; Knuth's method).
    pub fn poisson(&mut self, mean: f32) -> u32 {
        if mean <= 0.0 {
            return 0;
        }
        if mean > 30.0 {
            return (mean + mean.sqrt() * self.normal()).round().max(0.0) as u32;
        }
        let l = (-mean).exp();
        let (mut k, mut p) = (0, 1.0);
        loop {
            p *= self.f32();
            if p <= l {
                return k;
            }
            k += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_numbers_and_streams_differ() {
        let a: Vec<u64> = (0..4).map({
            let mut r = Rng::stream(7, 1);
            move |_| r.next_u64()
        }).collect();
        let b: Vec<u64> = (0..4).map({
            let mut r = Rng::stream(7, 1);
            move |_| r.next_u64()
        }).collect();
        let mut c = Rng::stream(7, 2);
        assert_eq!(a, b);
        assert_ne!(a[0], c.next_u64());
    }

    #[test]
    fn uniform_numbers_stay_in_range_and_average_a_half() {
        let mut r = Rng::new(3);
        let mut sum = 0.0;
        for _ in 0..10000 {
            let x = r.f32();
            assert!((0.0..1.0).contains(&x));
            sum += x;
        }
        assert!((sum / 10000.0 - 0.5).abs() < 0.02);
        assert!((0..1000).all(|_| r.below(7) < 7));
    }
}
