//! A walkable catchment northeast of the glade. Bedrock ledges shed rain onto
//! shallow gravel, sheltered soil pockets and a low apron of humus.
use super::VOXEL;
use bevy::prelude::*;
use facet::mat;

const PLANTS: &[(usize, f32, f32)] = &[
    (32,-28.,0.5), (29,-28.,-5.5), (30,-26.,4.5),
    (17,-21.,-7.5), (12,-20.75,3.5), (13,-20.,-4.75),
    (18,-20.,1.5), (13,-19.75,0.25), (15,-19.5,0.75),
    (13,-20.,-2.75), (14,-19.25,-3.25), (13,-19.,-4.25),
    (15,-22.,-1.75), (13,-22.25,-1.25), (13,-22.,-4.),
    (3,-24.25,1.), (9,-25.5,-6.5), (12,-24.5,-4.5),
];

pub(super) fn position(x: f32, z: f32) -> (f32, f32) { (-x, z - 21.5) }

pub(super) fn plants() -> impl Iterator<Item=(usize,f32,f32)> {
    PLANTS.iter().map(|&(species,x,z)| {
        let (x,z) = position(x,z);
        (species,x,z)
    })
}

pub(super) fn contains(g: IVec3) -> bool {
    (74..=120).contains(&g.x) && (-130..=-58).contains(&g.z)
}

pub(super) fn surface(g: IVec3) -> Option<(f32, u8)> {
    if !contains(g) { return None; }
    let x = -(g.x as f32) * VOXEL;
    let z = g.z as f32 * VOXEL + 21.5;
    let fold = (z*1.65).sin() * 0.22 + (z*0.82 + x*0.45).cos()*0.31;
    let mut high: f32 = 0.;
    let mut bench = 0;
    // The crests pitch toward the trail. Vary the setbacks of each course
    // to leave planting ledges and a narrow gully between the two spurs.
    for (id,(cx,cz,rx,rz,top)) in [
        (-24.5,-2.,3.8,6.6,1.05), (-24.8,-2.,3.0,5.5,2.0),
        (-25.4,-4.5,2.45,3.3,4.25), (-25.6,1.25,2.8,2.5,4.9),
        (-24.75,-1.8,1.9,1.65,3.35), (-22.75,-6.4,1.5,1.4,1.55),
    ].iter().copied().enumerate() {
        let dx = x-cx + fold;
        let dz = z-cz + 0.25*(x*2.3).sin();
        let edge = (rx-dx.abs()).min(rz-dz.abs()).min((rx+rz-0.75-dx.abs()-dz.abs())*0.72);
        let h = (top - 0.12 * dx + 0.10 * (z*1.7).sin()).min(edge * 4.7);
        if h > high { high = h; bench = id; }
    }
    if high <= 0.18 {
        if (-21.5..=-18.75).contains(&x) && (-7.9..=4.2).contains(&z) {
            let grade = (-18.75-x)*0.045 + 0.03 * (2.4*z).sin();
            return Some((0.045+grade, if z < -6. { mat::GRAVEL } else { mat::HUMUS }));
        }
        return None;
    }
    let pocket = (bench == 1 && (z + 1.7).abs() < 1.15)
        || (bench > 1 && (z-1.).abs() < 1.1) || (bench == 2 && z < -3.8);
    let m = if pocket && high > 1.6 { mat::SOIL }
        else if bench == 0 && high < 1.25 { mat::GRAVEL } else { mat::STONE };
    Some((high,m))
}

pub(super) fn root(mut g: IVec3) -> IVec3 {
    if let Some((h, _)) = surface(g) { g.y = (h / VOXEL).floor() as i32; }
    g
}
