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
}

#[derive(Clone)]
pub struct MaterialLook {
    pub name: &'static str,
    pub top: Color,
    pub side: Color,
}

#[derive(Resource, Clone)]
pub struct Palette {
    /// Indexed by material id; index 0 (air) is never drawn.
    pub looks: Vec<MaterialLook>,
    /// Faces whose normal.y is above this use the `top` color.
    pub top_threshold: f32,
    /// ± brightness variation per triangle, so neighbouring facets read apart.
    pub facet_jitter: f32,
}

impl Palette {
    pub fn look(&self, m: MaterialId) -> &MaterialLook {
        self.looks.get(m as usize).unwrap_or(&self.looks[mat::STONE as usize])
    }

    /// Materials the player can build with (everything except air).
    pub fn buildable(&self) -> impl Iterator<Item = (MaterialId, &MaterialLook)> {
        self.looks.iter().enumerate().skip(1).map(|(i, l)| (i as MaterialId, l))
    }
}

impl Default for Palette {
    fn default() -> Self {
        let look = |name, top: Color, side: Color| MaterialLook { name, top, side };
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
            ],
            top_threshold: 0.72,
            facet_jitter: 0.08,
        }
    }
}
