//! Genomes and Species (`docs/design/ecosystem/systems/genome.md`), for any
//! kind of organism: plants now, animals in the Wilding.
//!
//! - A Genome is `N` Dials, each 0..1 (genome R1); plants have
//!   [`PLANT_DIALS`] named by [`Dial`].
//! - [`inherit`] makes a newborn's Dials: each from its mother or a mate
//!   at even odds (or the mother's alone), then Mutation if the Epoch
//!   evolves (R4, R6, decisions O45).
//! - [`distance`] is the root mean squared Dial difference (R7).
//! - [`split`] divides one Species' members in two by two-means and says
//!   whether the groups are far enough apart and big enough to split (R8).
//! - [`Book`] lists every Species that ever lived, with its stable name,
//!   parent, birth Year and look (R10).

use crate::rng::Rng;
use crate::tuning::GenomeTuning;

/// The plant Dials (genome: Plant Dials), as indices into a plant Genome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dial {
    Stature = 0,
    Leaf,
    Wax,
    Seed,
    Bloom,
    /// Markers (D16): they only change how a plant looks.
    Hue,
    Crown,
    Branching,
    Droop,
    Bark,
}

pub const PLANT_DIALS: usize = 10;

impl Dial {
    pub const ALL: [Dial; PLANT_DIALS] = [Dial::Stature, Dial::Leaf, Dial::Wax, Dial::Seed, Dial::Bloom, Dial::Hue, Dial::Crown, Dial::Branching, Dial::Droop, Dial::Bark];

    pub fn name(self) -> &'static str {
        match self {
            Dial::Stature => "stature",
            Dial::Leaf => "leaf",
            Dial::Wax => "wax",
            Dial::Seed => "seed",
            Dial::Bloom => "bloom",
            Dial::Hue => "hue",
            Dial::Crown => "crown",
            Dial::Branching => "branching",
            Dial::Droop => "droop",
            Dial::Bark => "bark",
        }
    }

    /// The Dial's value in words, for inspecting (genome: Observer input).
    pub fn describe(self, v: f32) -> &'static str {
        let w = |lo, mid, hi| if v < 0.4 { lo } else if v > 0.6 { hi } else { mid };
        match self {
            Dial::Stature => w("short", "middling height", "tall"),
            Dial::Leaf => w("small-leaved", "mid-leaved", "broad-leaved"),
            Dial::Wax => w("bright green", "green", "waxy blue-grey"),
            Dial::Seed => w("many small seeds", "middling seeds", "few large seeds"),
            Dial::Crown => w("spired", "domed", "flat-topped"),
            Dial::Branching => w("sparse", "branching", "dense"),
            Dial::Droop => w("upswept", "spreading", "weeping"),
            Dial::Bark => w("pale-barked", "brown-barked", "dark-barked"),
            Dial::Bloom | Dial::Hue => "",
        }
    }
}

pub type PlantGenome = [f32; PLANT_DIALS];

/// Distance between two Genomes: the root of the mean squared difference
/// of their Dials (genome R7).
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().max(1) as f32;
    (a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>() / n).sqrt()
}

/// A newborn's Dials (genome R4, R6): each the mother's or the mate's at
/// even odds (the mother's when there is no mate), then, if `evolve`, each
/// moved with chance `mutation_rate` by a normal amount of width
/// `mutation_size`, clamped to 0..1.
pub fn inherit<const N: usize>(mother: &[f32; N], mate: Option<&[f32; N]>, evolve: bool, t: &GenomeTuning, rng: &mut Rng) -> [f32; N] {
    let mut d = *mother;
    if let Some(m) = mate {
        for (a, b) in d.iter_mut().zip(m) {
            if rng.chance(0.5) {
                *a = *b;
            }
        }
    }
    if evolve {
        for a in &mut d {
            if rng.chance(t.mutation_rate) {
                *a = (*a + rng.normal() * t.mutation_size).clamp(0.0, 1.0);
            }
        }
    }
    d
}

/// The mean of some Genomes.
pub fn centre<const N: usize>(members: impl Iterator<Item = [f32; N]>) -> [f32; N] {
    let mut sum = [0.0f64; N];
    let mut n = 0usize;
    for m in members {
        for (s, v) in sum.iter_mut().zip(m) {
            *s += v as f64;
        }
        n += 1;
    }
    sum.map(|s| (s / n.max(1) as f64) as f32)
}

/// Genome R8 on one Species' members: two-means from the member farthest
/// from the centre and the member farthest from that one, `split_rounds`
/// times. Returns which members go to the new Species (the smaller group),
/// or `None` when the groups' centres are within `species_distance` or a
/// group has under `min_species_pop` members.
pub fn split<const N: usize>(members: &[[f32; N]], t: &GenomeTuning) -> Option<Vec<bool>> {
    let min = t.min_species_pop.max(1) as usize;
    if members.len() < 2 * min {
        return None;
    }
    let (side, gap) = two_means(members, t.split_rounds);
    let nb = side.iter().filter(|s| **s).count();
    let na = members.len() - nb;
    if na < min || nb < min || gap <= t.species_distance {
        return None;
    }
    // The smaller group leaves; on a tie, the group without member 0 does
    // (genome edge cases).
    let new_is_b = if na == nb { !side[0] } else { nb < na };
    Some(if new_is_b { side } else { side.iter().map(|s| !s).collect() })
}

/// Two-means over some Genomes (genome R9): which group each falls in, and
/// the distance between the two groups' centres. Seeded from the member
/// farthest from the centre and the one farthest from that.
pub fn two_means<const N: usize>(members: &[[f32; N]], rounds: u32) -> (Vec<bool>, f32) {
    if members.len() < 2 {
        return (vec![false; members.len()], 0.0);
    }
    let c = centre(members.iter().copied());
    let far = |from: &[f32; N]| members.iter().enumerate().fold((0, -1.0f32), |best, (i, m)| {
        let d = distance(m, from);
        if d > best.1 { (i, d) } else { best }
    }).0;
    let a0 = far(&c);
    let b0 = far(&members[a0]);
    let (mut ca, mut cb) = (members[a0], members[b0]);
    let mut side = vec![false; members.len()];
    for _ in 0..rounds.max(1) {
        for (s, m) in side.iter_mut().zip(members) {
            *s = distance(m, &cb) < distance(m, &ca);
        }
        ca = centre(members.iter().zip(&side).filter(|(_, s)| !**s).map(|(m, _)| *m));
        cb = centre(members.iter().zip(&side).filter(|(_, s)| **s).map(|(m, _)| *m));
    }
    (side, distance(&ca, &cb))
}

/// One Species (genome R10).
#[derive(Clone, Debug, PartialEq)]
pub struct Species {
    pub id: u32,
    pub name: String,
    /// What kind of organism: for plants, the Form (`flora::Form as u8`).
    pub kind: u8,
    pub parent: Option<u32>,
    pub born_year: u32,
    /// Its centre at its birth (genome R10).
    pub look: Vec<f32>,
    /// Living members and their centre, as of the last count.
    pub members: u32,
    pub centre: Vec<f32>,
    /// The two-means gap of its members at the last Species check: how
    /// near it is to splitting (it splits past `species_distance`).
    pub gap: f32,
    /// The Year its last member died, once it has.
    pub died_year: Option<u32>,
}

impl Species {
    pub fn alive(&self) -> bool {
        self.died_year.is_none()
    }
}

/// Every Species that ever lived, by id (ids are indices).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub species: Vec<Species>,
}

impl Book {
    /// Add a Species and name it from the world seed and its id.
    pub fn add(&mut self, seed: u32, kind: u8, kind_word: &str, parent: Option<u32>, year: u32, look: Vec<f32>) -> u32 {
        let id = self.species.len() as u32;
        let name = format!("{} {kind_word}", name(seed, id));
        self.species.push(Species { id, name, kind, parent, born_year: year, centre: look.clone(), look, members: 0, gap: 0.0, died_year: None });
        id
    }

    pub fn get(&self, id: u32) -> Option<&Species> {
        self.species.get(id as usize)
    }

    pub fn alive(&self) -> impl Iterator<Item = &Species> {
        self.species.iter().filter(|s| s.alive())
    }

    /// The chain of parents from `id` back to its founder (`id` first).
    pub fn ancestry(&self, id: u32) -> Vec<u32> {
        let mut out = vec![id];
        let mut at = id;
        while let Some(p) = self.get(at).and_then(|s| s.parent) {
            out.push(p);
            at = p;
        }
        out
    }
}

/// A pronounceable name for Species `id` of a world: two or three
/// syllables, capitalized (genome R10). The same inputs always give the
/// same name.
pub fn name(seed: u32, id: u32) -> String {
    const ONSET: [&str; 18] = ["b", "d", "f", "g", "h", "k", "l", "m", "n", "p", "r", "s", "t", "v", "th", "br", "st", "gl"];
    const VOWEL: [&str; 8] = ["a", "e", "i", "o", "u", "ae", "ia", "ou"];
    const CODA: [&str; 8] = ["", "", "n", "r", "l", "s", "m", "th"];
    let mut rng = Rng::stream(seed, 0x6e61_6d65_0000_0000 | id as u64);
    let syllables = 2 + rng.below(2);
    let mut s = String::new();
    for k in 0..syllables {
        s += ONSET[rng.below(ONSET.len())];
        s += VOWEL[rng.below(VOWEL.len())];
        if k + 1 == syllables {
            s += CODA[rng.below(CODA.len())];
        }
    }
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tuning::Tuning;

    fn genome() -> GenomeTuning {
        Tuning::shipped().greening.genome
    }

    #[test]
    fn a_newborn_takes_each_dial_from_one_parent_without_mutation() {
        let t = genome();
        let mut rng = Rng::new(1);
        let (mother, mate) = ([0.2, 0.4, 0.6, 0.8, 1.0], [0.4, 0.4, 0.4, 0.4, 0.0]);
        let mut from_mate = 0;
        for _ in 0..200 {
            let d = inherit(&mother, Some(&mate), false, &t, &mut rng);
            for i in 0..5 {
                assert!(d[i] == mother[i] || d[i] == mate[i], "{d:?}");
                from_mate += (d[i] == mate[i] && mate[i] != mother[i]) as u32;
            }
        }
        assert!((300..500).contains(&from_mate), "about half the differing Dials come from the mate: {from_mate} of 800");
        let selfed = inherit(&[0.2, 0.4, 0.6, 0.8, 1.0], None, false, &t, &mut rng);
        assert_eq!(selfed, [0.2, 0.4, 0.6, 0.8, 1.0]);
    }

    #[test]
    fn mutation_moves_dials_a_little_and_keeps_them_in_range() {
        let mut t = genome();
        t.mutation_rate = 1.0;
        let mut rng = Rng::new(2);
        let mut moved = 0;
        for _ in 0..200 {
            let d = inherit(&[0.0, 1.0, 0.5, 0.5, 0.5], None, true, &t, &mut rng);
            assert!(d.iter().all(|v| (0.0..=1.0).contains(v)));
            moved += (d[2] != 0.5) as u32;
            assert!((d[2] - 0.5).abs() < t.mutation_size * 6.0);
        }
        assert!(moved > 190);
    }

    #[test]
    fn two_far_apart_groups_split_and_one_blend_does_not() {
        let t = genome();
        let mut rng = Rng::new(3);
        let mut two: Vec<[f32; 2]> = (0..40).map(|_| [0.2 + rng.range(-0.03, 0.03), 0.5]).collect();
        two.extend((0..60).map(|_| [0.7 + rng.range(-0.03, 0.03), 0.5]));
        let side = split(&two, &t).expect("splits");
        // The smaller group (the first 40) is the one that leaves.
        assert!(side[..40].iter().all(|s| *s) && side[40..].iter().all(|s| !*s));
        let one: Vec<[f32; 2]> = (0..100).map(|_| [0.5 + rng.range(-0.1, 0.1), 0.5]).collect();
        assert!(split(&one, &t).is_none());
        let small: Vec<[f32; 2]> = two[..50].to_vec();
        assert!(split(&small, &t).is_none(), "under 2 x min_species_pop");
    }

    #[test]
    fn names_are_stable_pronounceable_and_differ() {
        assert_eq!(name(7, 3), name(7, 3));
        assert_ne!(name(7, 3), name(7, 4));
        let n = name(11, 0);
        assert!(n.len() >= 3 && n.chars().next().unwrap().is_uppercase(), "{n}");
        let mut book = Book::default();
        let a = book.add(7, 2, "pine", None, 0, vec![0.5; 5]);
        let b = book.add(7, 2, "pine", Some(a), 40, vec![0.6; 5]);
        assert_eq!(book.ancestry(b), vec![b, a]);
        assert!(book.get(b).unwrap().name.ends_with(" pine"));
    }
}
