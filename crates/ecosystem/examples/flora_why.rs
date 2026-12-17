//! Why is land bare? Loads a Greening Snapshot and, for every habitable land
//! Column with no Sward and no plant, which factor limits a grass seedling;
//! then, for every land Column with no single plant, which factor limits a
//! seedling of each other Form.
use ecosystem::flora::{Form, NONE, habitable, traits};
use ecosystem::{Tuning, epochs, greening};

fn main() {
    let path = std::env::args().nth(1).expect("a greening-*.snap path");
    let t = Tuning::shipped();
    let (mut g, mut flora, _) = greening::load(std::path::Path::new(&path)).expect("snapshot");
    epochs::derive(&mut g, &t, flora.seed);
    flora.refresh(&mut g, &t);
    let row = *t.greening.form(Form::Grass);
    let (mut land, mut bare, mut lim) = (0, 0, [0u32; 4]);
    let mut vig = [0u32; 5];
    for c in 0..g.len() {
        if !habitable(&g, c) { continue; }
        land += 1;
        if flora.sward_species[c] != NONE || flora.plant_at(c).is_some() { continue; }
        bare += 1;
        let tr = traits(&row, &[0.5; 10], &t);
        let (v, f) = flora.seedling_vigor(&g, c, Form::Grass, &row, &tr, &t);
        let k = (0..4).min_by(|a, b| f[*a].total_cmp(&f[*b])).unwrap();
        lim[k] += 1;
        vig[((v * 5.0) as usize).min(4)] += 1;
    }
    let mut m: Vec<f32> = (0..g.len()).filter(|&c| habitable(&g, c)).map(|c| g.moisture[c]).collect();
    m.sort_by(f32::total_cmp);
    println!("land Moisture deciles: {:?}", (0..=10).map(|k| m[(k * (m.len() - 1)) / 10]).collect::<Vec<_>>());
    let dec = |mut v: Vec<f32>| { v.sort_by(f32::total_cmp); (0..=10).map(|k| v[(k * (v.len() - 1)) / 10]).collect::<Vec<_>>() };
    let landc: Vec<usize> = (0..g.len()).filter(|&c| habitable(&g, c)).collect();
    println!("water {:?}", dec(landc.iter().map(|&c| g.water[c]).collect()));
    println!("cap {:?}", dec(landc.iter().map(|&c| g.capacity(c, &t)).collect()));
    println!("rain {:?}", dec(landc.iter().map(|&c| g.rain[c]).collect()));
    println!("warmth {:?}", dec(landc.iter().map(|&c| g.warmth[c]).collect()));
    println!("land {land}, bare {bare} ({:.0}%)", bare as f32 / land as f32 * 100.0);
    println!("limiting [light, water, soil, warmth]: {lim:?}");
    println!("grass seedling vigor by fifths: {vig:?} (hard_vigor {})", t.greening.flora.hard_vigor);
    let free: Vec<usize> = landc.iter().copied().filter(|&c| flora.plant_at(c).is_none()).collect();
    println!("land with no single plant: {} ({:.0}%)", free.len(), free.len() as f32 / land as f32 * 100.0);
    for form in [Form::Flower, Form::Bush, Form::Tree, Form::Vine] {
        let row = *t.greening.form(form);
        let tr = traits(&row, &[0.5; 10], &t);
        let (mut lim, mut vig) = ([0u32; 4], [0u32; 5]);
        for &c in &free {
            let (v, f) = flora.seedling_vigor(&g, c, form, &row, &tr, &t);
            lim[(0..4).min_by(|a, b| f[*a].total_cmp(&f[*b])).unwrap()] += 1;
            vig[((v * 5.0) as usize).min(4)] += 1;
        }
        println!("{form:?} seedlings there: limiting [light, water, soil, warmth] {lim:?}, vigor by fifths {vig:?}");
    }
}
