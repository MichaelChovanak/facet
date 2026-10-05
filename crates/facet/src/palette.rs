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
    /// Mortar color for joints between placed blocks.
    pub grout: Color,
    /// Half-width of a mortar line, in meters.
    pub grout_half_width: f32,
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
        Self {
            looks: vec![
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
            ],
            top_threshold: 0.72,
            facet_jitter: 0.08,
            stone_jitter: 0.0,
            // Dark mortar: reads as a recessed joint against both stone and brick.
            grout: Color::srgb(0.33, 0.31, 0.28),
            grout_half_width: 0.06,
        }
    }
}
