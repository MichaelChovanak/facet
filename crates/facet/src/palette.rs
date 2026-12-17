//! Material colors. The low-poly look is flat color per triangle: each
//! material has a "top" color for faces that point up (grass on soil, snow
//! caps) and a "side" color for steep faces (dirt banks, rock cliffs).

use bevy::prelude::*;

use crate::field::MaterialId;

pub mod mat {
    use crate::field::MaterialId;
    pub const SOIL: MaterialId = 1;
    pub const STONE: MaterialId = 2;
    pub const SAND: MaterialId = 3;
    pub const SNOW: MaterialId = 4;
    pub const WOOD: MaterialId = 5;
    pub const BRICK: MaterialId = 6;
    /// Cut-stone shades: each placed stone block picks one, so neighbouring
    /// stones read as separate pieces.
    pub const CUT_STONE: [MaterialId; 4] = [7, 8, 9, 10];
    /// Tree materials (grown by `trees::Forest`, never offered as tools).
    pub const BARK: MaterialId = 11;
    pub const PALM_BARK: MaterialId = 12;
    pub const NEEDLES: MaterialId = 13;
    /// Leaf shades, dark (shaded, low in the crown) to light (sunlit top).
    pub const LEAVES: [MaterialId; 3] = [14, 15, 16];
    pub const FRONDS: MaterialId = 17;
    /// Built from what's gathered: dirt rammed into blocks, leaves bundled
    /// into thatch. (Wood builds as `WOOD` planks, stone as `CUT_STONE`.)
    pub const EARTH: MaterialId = 18;
    pub const THATCH: MaterialId = 19;
    /// Soil Layers of the living Ground (`living`): Topsoil is `SOIL` and
    /// Bedrock `STONE`. Their looks come from the ecosystem tuning file.
    pub const SUBSOIL: MaterialId = 20;
    pub const HUMUS: MaterialId = 21;
    pub const LITTER: MaterialId = 22;
    pub const GRAVEL: MaterialId = 23;
    /// Plants of the living world (`living`, flora R26 to R28, D16):
    /// `LEAF_HUES` leaf colours (the `hue` Dial), each in `LEAF_SHADES`
    /// shades from fresh to waxy (the `wax` Dial); flower and fruit hues
    /// (`bloom`); bark tones (`bark`); the ground tint under grass of each
    /// leaf hue; and Topsoil with no grass. `living` sets their colours from
    /// the ecosystem tuning.
    pub const LEAF_HUES: usize = 16;
    pub const LEAF_SHADES: usize = 4;
    pub const PLANT_LEAF: MaterialId = 24;
    pub const BLOOMS: usize = 16;
    pub const PLANT_BLOOM: MaterialId = PLANT_LEAF + (LEAF_HUES * LEAF_SHADES) as MaterialId;
    pub const BARKS: usize = 8;
    pub const PLANT_BARK: MaterialId = PLANT_BLOOM + BLOOMS as MaterialId;
    pub const GRASS_TINT: MaterialId = PLANT_BARK + BARKS as MaterialId;
    pub const BARE_SOIL: MaterialId = GRASS_TINT + LEAF_HUES as MaterialId;

    /// The leaf material of hue `h` and shade `s`.
    pub fn plant_leaf(h: usize, s: usize) -> MaterialId {
        PLANT_LEAF + (h.min(LEAF_HUES - 1) * LEAF_SHADES + s.min(LEAF_SHADES - 1)) as MaterialId
    }

    pub fn is_bloom(m: MaterialId) -> bool {
        (PLANT_BLOOM..PLANT_BARK).contains(&m)
    }

    pub fn is_grass_tint(m: MaterialId) -> bool {
        (GRASS_TINT..BARE_SOIL).contains(&m)
    }

    /// Foliage of any tree: a wisp to cut through.
    pub fn is_foliage(m: MaterialId) -> bool {
        matches!(m, NEEDLES | FRONDS) || LEAVES.contains(&m) || (PLANT_LEAF..PLANT_BLOOM).contains(&m)
    }

    /// Natural ground: what everything else stands on. A piece of the world
    /// that no longer touches any of it (a felled treetop, a cut-off wall)
    /// is floating.
    pub fn is_ground(m: MaterialId) -> bool {
        matches!(m, SOIL | STONE | SAND | SNOW | SUBSOIL | HUMUS | LITTER | GRAVEL | BARE_SOIL) || is_grass_tint(m)
    }

    /// Grown by a tree: trunks, branches and foliage.
    pub fn is_tree(m: MaterialId) -> bool {
        (BARK..=FRONDS).contains(&m) || (PLANT_LEAF..GRASS_TINT).contains(&m)
    }

    /// How packed a sample of `m` is, relative to soil (1): (see `give`)
    /// how well it stands up to a blow. Foliage is a wisp; stone and brick
    /// are packed.
    pub fn density(m: MaterialId) -> f32 {
        match m {
            m if is_foliage(m) || is_bloom(m) => 0.1,
            THATCH => 0.15,
            SNOW => 0.3,
            WOOD | BARK | PALM_BARK => 0.8,
            m if (PLANT_BARK..GRASS_TINT).contains(&m) => 0.8,
            SAND => 0.9,
            EARTH => 1.2,
            BRICK => 2.0,
            STONE => 2.5,
            m if CUT_STONE.contains(&m) => 2.5,
            _ => 1.0,
        }
    }

    /// What one built sample costs (and gives back when it's broken): a
    /// 1 m block of anything is 16.
    pub const BUILT: f32 = 0.25;

    /// What breaking a sample of `m` yields. Built things give back what
    /// they cost (`BUILT`); the wild world gives more, the denser the
    /// richer: a felled tree's whole crown is ten bundles of thatch, its
    /// trunk a few blocks of planks, and a few slashes break a block's
    /// worth of earth or rock.
    pub fn yield_of(m: MaterialId) -> f32 {
        match m {
            m if is_foliage(m) || is_bloom(m) => 0.02,
            BARK | PALM_BARK => 0.5,
            m if (PLANT_BARK..GRASS_TINT).contains(&m) => 0.5,
            SOIL | SUBSOIL | HUMUS | LITTER | GRAVEL | BARE_SOIL => 0.75,
            m if is_grass_tint(m) => 0.75,
            STONE => 0.8,
            _ => BUILT,
        }
    }

    /// The most a carve can give way in anything (`give`'s ceiling).
    pub const MAX_GIVE: f32 = 1.7;

    /// How much of a blow `m` gives way to, relative to soil: a carve is
    /// this many times as thick where it meets `m`. Soft stuff (foliage,
    /// snow) gives way to more of it, dense stuff (stone, brick) to less,
    /// so a weak blow barely marks rock.
    pub fn give(m: MaterialId) -> f32 {
        (1.0 / density(m).sqrt()).clamp(0.6, MAX_GIVE)
    }

    /// `give` to a blow that cuts through `bite` (0..1) of a tough
    /// material's resistance: an edge bites into rock that bare fists
    /// barely mark. Soft stuff gives way the same either way.
    pub fn give_to(m: MaterialId, bite: f32) -> f32 {
        let g = give(m);
        if g < 1.0 { g.powf(1.0 - bite.clamp(0.0, 1.0)) } else { g }
    }
}

#[derive(Clone)]
pub struct MaterialLook {
    pub name: &'static str,
    pub top: Color,
    pub side: Color,
    /// Internal materials (grout, stone shades) aren't offered as tools.
    pub hidden: bool,
}

#[derive(Resource, Clone)]
pub struct Palette {
    /// Indexed by material id; index 0 (air) is never drawn.
    pub looks: Vec<MaterialLook>,
    /// Faces whose normal.y is above this use the `top` color.
    pub top_threshold: f32,
    /// ± brightness variation per triangle, so neighbouring facets read apart
    /// (natural terrain only).
    pub facet_jitter: f32,
    /// ± brightness variation per placed masonry stone. Each stone is one
    /// even color, so blocks read as clean, distinct pieces.
    pub stone_jitter: f32,
    /// How much fully enclosed facets darken (baked ambient occlusion).
    pub ao_strength: f32,
    /// How far (meters) occlusion looks out from each facet.
    pub ao_radius: f32,
}

impl Palette {
    pub fn look(&self, m: MaterialId) -> &MaterialLook {
        self.looks.get(m as usize).unwrap_or(&self.looks[mat::STONE as usize])
    }

    /// Materials the player can build with (everything except air).
    pub fn buildable(&self) -> impl Iterator<Item = (MaterialId, &MaterialLook)> {
        self.looks.iter().enumerate().skip(1).filter(|(_, l)| !l.hidden).map(|(i, l)| (i as MaterialId, l))
    }
}

impl Default for Palette {
    fn default() -> Self {
        let look = |name, top: Color, side: Color| MaterialLook { name, top, side, hidden: false };
        let internal = |name, top: Color, side: Color| MaterialLook { name, top, side, hidden: true };
        let cut = |name, r: f32, g: f32, b: f32| internal(name, Color::srgb(r + 0.04, g + 0.04, b + 0.04), Color::srgb(r, g, b));
        let rock = Color::srgb(0.50, 0.49, 0.52);
        let mut looks = vec![
                look("air", Color::NONE, Color::NONE),
                look("soil", Color::srgb(0.45, 0.66, 0.31), Color::srgb(0.53, 0.39, 0.26)),
                look("stone", Color::srgb(0.58, 0.57, 0.59), rock),
                look("sand", Color::srgb(0.89, 0.81, 0.58), Color::srgb(0.80, 0.71, 0.50)),
                look("snow", Color::srgb(0.94, 0.96, 0.99), rock),
                look("wood", Color::srgb(0.63, 0.45, 0.27), Color::srgb(0.52, 0.35, 0.21)),
                look("brick", Color::srgb(0.70, 0.36, 0.28), Color::srgb(0.62, 0.30, 0.24)),
                cut("cut stone a", 0.60, 0.59, 0.58),
                cut("cut stone b", 0.52, 0.52, 0.54),
                cut("cut stone c", 0.64, 0.61, 0.56),
                cut("cut stone d", 0.55, 0.56, 0.60),
                internal("bark", Color::srgb(0.46, 0.34, 0.24), Color::srgb(0.40, 0.29, 0.20)),
                internal("palm bark", Color::srgb(0.64, 0.53, 0.38), Color::srgb(0.57, 0.46, 0.32)),
                internal("needles", Color::srgb(0.21, 0.44, 0.27), Color::srgb(0.17, 0.38, 0.24)),
                internal("leaves dark", Color::srgb(0.32, 0.53, 0.21), Color::srgb(0.28, 0.47, 0.19)),
                internal("leaves", Color::srgb(0.40, 0.60, 0.23), Color::srgb(0.35, 0.54, 0.21)),
                internal("leaves light", Color::srgb(0.50, 0.65, 0.25), Color::srgb(0.44, 0.59, 0.23)),
                internal("fronds", Color::srgb(0.38, 0.62, 0.22), Color::srgb(0.32, 0.55, 0.20)),
                look("packed earth", Color::srgb(0.58, 0.44, 0.30), Color::srgb(0.50, 0.37, 0.25)),
                look("thatch", Color::srgb(0.55, 0.58, 0.27), Color::srgb(0.47, 0.50, 0.23)),
                // (Placeholders: `living` sets these from the tuning file.)
                look("subsoil", Color::srgb(0.62, 0.50, 0.33), Color::srgb(0.70, 0.54, 0.34)),
                look("humus", Color::srgb(0.27, 0.22, 0.15), Color::srgb(0.24, 0.18, 0.12)),
                look("litter", Color::srgb(0.47, 0.36, 0.20), Color::srgb(0.40, 0.30, 0.18)),
                look("gravel", Color::srgb(0.62, 0.60, 0.55), Color::srgb(0.55, 0.53, 0.49)),
            ];
        // The living world's plants (placeholders: `living` sets these from
        // the tuning file).
        let green = (Color::srgb(0.32, 0.52, 0.22), Color::srgb(0.28, 0.46, 0.20));
        looks.extend((0..mat::LEAF_HUES * mat::LEAF_SHADES).map(|_| internal("plant leaves", green.0, green.1)));
        looks.extend((0..mat::BLOOMS).map(|_| internal("plant bloom", Color::srgb(0.9, 0.5, 0.6), Color::srgb(0.8, 0.45, 0.55))));
        looks.extend((0..mat::BARKS).map(|_| internal("plant bark", Color::srgb(0.45, 0.34, 0.24), Color::srgb(0.40, 0.30, 0.21))));
        looks.extend((0..mat::LEAF_HUES).map(|_| internal("grass", green.0, Color::srgb(0.53, 0.39, 0.26))));
        looks.push(internal("bare soil", Color::srgb(0.55, 0.43, 0.29), Color::srgb(0.53, 0.39, 0.26)));
        Self {
            looks,
            top_threshold: 0.72,
            facet_jitter: 0.08,
            stone_jitter: 0.0,
            ao_strength: 0.6,
            ao_radius: 1.0,
        }
    }
}
