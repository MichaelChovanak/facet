//! Top-down PNG maps of every Ground field (Ground: Observer input), one
//! pixel per Column, north (-Z) up. Colors are placeholders; scales are
//! fixed (not stretched to each map), so maps of different Epochs and
//! seeds compare by eye.
//!
//! [`write_epoch`] writes one folder of maps for one Epoch's Ground;
//! [`write_flora`] adds the plant maps of an Epoch with life (Species,
//! Forms, canopy height, vigor); [`write_viewer`] writes an `index.html`
//! that lays every Epoch's maps side by side, with each timelapse (the
//! Shaping's, the Greening's) on a slider.

use std::path::Path;

use crate::flora::{Flora, Form, NONE};
use crate::ground::{Ground, WaterKind};

pub type Rgb = [u8; 3];

pub fn write_png(path: &Path, w: usize, h: usize, rgb: &[u8]) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(std::io::Error::other)?;
    writer.write_image_data(rgb).map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

/// A gradient through evenly spaced stops.
fn ramp(stops: &[Rgb], t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let k = (t.floor() as usize).min(stops.len() - 2);
    lerp(stops[k], stops[k + 1], t - k as f32)
}

fn shade(c: Rgb, s: f32) -> Rgb {
    c.map(|v| (v as f32 * s).clamp(0.0, 255.0) as u8)
}

/// Lambert hillshade from the north-west, 0.35..1.
fn hillshade(g: &Ground, i: usize) -> f32 {
    let (gx, gz) = g.gradient(&g.height, i);
    let n = [-gx, 1.0, -gz];
    let len = (n[0] * n[0] + 1.0 + n[2] * n[2]).sqrt();
    let l = [-0.5f32, 0.7, -0.5];
    let ll = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let d = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]) / (len * ll);
    0.35 + 0.65 * d.max(0.0)
}

pub fn water_color(k: WaterKind) -> Option<Rgb> {
    match k {
        WaterKind::None => None,
        WaterKind::Stream => Some([110, 170, 230]),
        WaterKind::River => Some([30, 90, 210]),
        WaterKind::Lake => Some([40, 150, 170]),
        WaterKind::Sea => Some([20, 50, 120]),
    }
}

/// The fields a map can show, with their file names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Relief,
    Height,
    Water,
    Flow,
    Moisture,
    SoilDepth,
    Light,
    Warmth,
    Cover,
    Shade,
}

impl Field {
    pub const ALL: [Field; 10] = [Field::Relief, Field::Height, Field::Water, Field::Flow, Field::Moisture, Field::SoilDepth, Field::Light, Field::Warmth, Field::Cover, Field::Shade];

    pub fn file(self) -> &'static str {
        match self {
            Field::Relief => "relief",
            Field::Height => "height",
            Field::Water => "water",
            Field::Flow => "flow",
            Field::Moisture => "moisture",
            Field::SoilDepth => "soil_depth",
            Field::Light => "light",
            Field::Warmth => "warmth",
            Field::Cover => "cover",
            Field::Shade => "shade",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.file() == s || f.file().replace('_', "-") == s)
    }
}

/// Fixed scales for the maps.
#[derive(Clone, Copy, Debug)]
pub struct Scales {
    /// Height range (m) of the height map.
    pub height: (f32, f32),
    /// Soil depth (m) shown as full.
    pub soil: f32,
    /// Warmth range (°C).
    pub warmth: (f32, f32),
    /// Flow (m3 per Year) shown as full.
    pub flow: f32,
}

impl Scales {
    /// Scales for a run: heights from the Landform, the rest from tuning.
    pub fn for_run(landform: &Ground, tuning: &crate::tuning::Tuning) -> Self {
        let (lo, hi) = landform.height.iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
        let sh = &tuning.shaping;
        Self {
            height: (lo.min(landform.sea_level - 5.0), hi.max(lo + 1.0)),
            soil: tuning.landform.soil_depth_flat * 2.0,
            warmth: (sh.sea_warmth - 10.0, sh.sea_warmth + sh.warmth_noise.max(1.0)),
            flow: sh.river_threshold * 20.0,
        }
    }
}

/// One Column's color on a map of `field`.
pub fn color(g: &Ground, field: Field, i: usize, s: &Scales) -> Rgb {
    let unit = |v: f32, lo: f32, hi: f32| ((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    match field {
        Field::Relief => {
            let land = ramp(&[[70, 120, 60], [120, 150, 80], [150, 130, 100], [200, 200, 200], [250, 250, 255]], unit(g.height[i], g.sea_level, s.height.1));
            match water_color(g.water_kind[i]) {
                Some(w) => shade(w, 0.75 + 0.25 * hillshade(g, i)),
                None => shade(land, hillshade(g, i)),
            }
        }
        Field::Height => {
            let v = (unit(g.height[i], s.height.0, s.height.1) * 255.0).round() as u8;
            [v, v, v]
        }
        Field::Water => {
            let base = shade([160, 160, 160], hillshade(g, i));
            water_color(g.water_kind[i]).unwrap_or(base)
        }
        Field::Flow => {
            let t = (g.flow[i].max(0.0) + 1.0).ln() / (s.flow + 1.0).ln();
            ramp(&[[0, 0, 0], [20, 40, 120], [60, 140, 230], [255, 255, 255]], t)
        }
        Field::Moisture => ramp(&[[140, 90, 40], [210, 200, 110], [70, 170, 70], [30, 90, 200]], g.moisture[i]),
        Field::SoilDepth => ramp(&[[0, 0, 0], [110, 70, 40], [190, 140, 80], [255, 240, 200]], unit(g.soil_depth(i), 0.0, s.soil)),
        Field::Light => ramp(&[[0, 0, 0], [120, 90, 30], [250, 230, 120], [255, 255, 255]], g.light[i]),
        Field::Warmth => ramp(&[[40, 60, 200], [120, 200, 230], [240, 230, 120], [220, 60, 40]], unit(g.warmth[i], s.warmth.0, s.warmth.1)),
        Field::Cover => ramp(&[[0, 0, 0], [40, 160, 60]], g.cover[i]),
        Field::Shade => ramp(&[[255, 255, 255], [20, 40, 20]], g.shade[i]),
    }
}

/// A map of `field`, as RGB bytes (n × n, north up).
pub fn render(g: &Ground, field: Field, s: &Scales) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(g.len() * 3);
    for i in 0..g.len() {
        rgb.extend_from_slice(&color(g, field, i, s));
    }
    rgb
}

/// Height change from `before` to `after`: red where the ground was worn
/// down, blue where sediment built it up, full at ±`range` m.
pub fn render_change(before: &Ground, after: &Ground, range: f32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(after.len() * 3);
    for i in 0..after.len() {
        let d = after.height[i] - before.height[i];
        let t = (d.abs() / range).sqrt().clamp(0.0, 1.0);
        let c = if d < 0.0 { lerp([235, 235, 235], [200, 30, 20], t) } else { lerp([235, 235, 235], [20, 60, 210], t) };
        rgb.extend_from_slice(&shade(c, 0.8 + 0.2 * hillshade(after, i)));
    }
    rgb
}

/// Every field of one Epoch's Ground into `dir` (and `change.png` when
/// `before` is given).
pub fn write_epoch(dir: &Path, g: &Ground, s: &Scales, before: Option<&Ground>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for f in Field::ALL {
        write_png(&dir.join(format!("{}.png", f.file())), g.n, g.n, &render(g, f, s))?;
    }
    if let Some(b) = before {
        write_png(&dir.join("change.png"), g.n, g.n, &render_change(b, g, 2.0))?;
    }
    Ok(())
}

/// The plant maps (flora: Observer input), with their file names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloraField {
    /// Each Column in the colour of the Species with the most leaf over it.
    Species,
    /// The Form with the most leaf over it.
    Forms,
    /// The tallest crown's height.
    Canopy,
    /// Vigor of the plant rooted there (or the Sward).
    Vigor,
}

impl FloraField {
    pub const ALL: [FloraField; 4] = [FloraField::Species, FloraField::Forms, FloraField::Canopy, FloraField::Vigor];

    pub fn file(self) -> &'static str {
        match self {
            FloraField::Species => "species",
            FloraField::Forms => "forms",
            FloraField::Canopy => "canopy",
            FloraField::Vigor => "vigor",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.file() == s)
    }
}

/// A Form's colour on the maps (placeholder).
pub fn form_color(f: Form) -> Rgb {
    match f {
        Form::Grass => [170, 200, 90],
        Form::Shrub => [150, 140, 60],
        Form::Broadleaf => [40, 130, 50],
        Form::Pine => [20, 80, 70],
        Form::Palm => [210, 170, 60],
    }
}

/// A Species' colour: its Form's colour, turned by a hue from its id so
/// relatives differ but stay near their Form.
pub fn species_color(flora: &Flora, id: u32) -> Rgb {
    let Some(s) = flora.book.get(id) else { return [0, 0, 0] };
    let base = form_color(Form::from_u8(s.kind));
    let mut h = (id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    let mut jitter = || {
        h = h.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((h >> 33) % 120) as i32 - 60
    };
    let d = [jitter(), jitter(), jitter()];
    [0, 1, 2].map(|k| (base[k] as i32 + d[k]).clamp(0, 255) as u8)
}

/// One Column's colour on a plant map.
pub fn flora_color(g: &Ground, flora: &Flora, field: FloraField, i: usize) -> Rgb {
    if let Some(w) = water_color(g.water_kind[i]).filter(|_| g.water_kind[i].is_water()) {
        return shade(w, 0.75 + 0.25 * hillshade(g, i));
    }
    let bare = shade([120, 110, 100], hillshade(g, i));
    let p = &flora.patches[i];
    match field {
        FloraField::Species => if p.species == NONE { bare } else { shade(species_color(flora, p.species), 0.6 + 0.4 * hillshade(g, i)) },
        FloraField::Forms => {
            let leaf: Vec<f32> = (0..crate::flora::FORMS).map(|k| p.leaf_low[k] + p.leaf_high[k]).collect();
            let (k, most) = leaf.iter().enumerate().fold((0, 0.0f32), |b, (k, v)| if *v > b.1 { (k, *v) } else { b });
            if most <= 0.0 { bare } else { shade(form_color(Form::ALL[k]), 0.6 + 0.4 * hillshade(g, i)) }
        }
        FloraField::Canopy => if p.canopy <= 0.0 { bare } else { ramp(&[[200, 230, 150], [60, 160, 60], [10, 60, 30], [0, 20, 10]], p.canopy / 25.0) },
        FloraField::Vigor => {
            let v = flora.plant_at(i).map(|p| p.vigor).or_else(|| (flora.sward_species[i] != NONE).then(|| flora.sward_vigor[i]));
            match v {
                Some(v) => ramp(&[[200, 40, 30], [230, 210, 60], [40, 170, 60]], v),
                None => bare,
            }
        }
    }
}

pub fn render_flora(g: &Ground, flora: &Flora, field: FloraField) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(g.len() * 3);
    for i in 0..g.len() {
        rgb.extend_from_slice(&flora_color(g, flora, field, i));
    }
    rgb
}

/// Every plant map of one Epoch into `dir`.
pub fn write_flora(dir: &Path, g: &Ground, flora: &Flora) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for f in FloraField::ALL {
        write_png(&dir.join(format!("{}.png", f.file())), g.n, g.n, &render_flora(g, flora, f))?;
    }
    Ok(())
}

/// A static page showing each Epoch's maps in a row per field, each
/// timelapse (title, frame files) on a slider, and the run's report.
pub fn write_viewer(root: &Path, epochs: &[&str], timelapses: &[(&str, Vec<String>)], report: &str) -> std::io::Result<()> {
    let mut fields: Vec<&str> = FloraField::ALL.iter().map(|f| f.file()).collect();
    fields.extend(Field::ALL.iter().map(|f| f.file()));
    fields.push("change");
    let mut html = String::from(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Living map: Epochs</title><style>\
body{font:14px system-ui,sans-serif;margin:16px;background:#1b1d21;color:#ddd}h1,h2{font-weight:600}\
table{border-collapse:collapse}td,th{padding:4px;vertical-align:top;text-align:center}\
img{width:300px;image-rendering:pixelated;cursor:zoom-in;border:1px solid #333}img.big{width:900px}\
pre{background:#111;padding:12px;overflow:auto;max-width:1400px}</style></head><body>\n<h1>Living map: Epochs</h1>\n\
<p>Each column is one Epoch's result, each row one field (north is up; click a map to enlarge it). The scales are fixed, so maps compare across Epochs and seeds. Plant maps: <b>species</b> colours each Column by the Species with the most leaf over it (relatives near their Form's colour), <b>forms</b> by Form (grass light green, shrub olive, broadleaf green, pine dark teal, palm gold), <b>canopy</b> by the tallest crown (light to dark up to 25 m), <b>vigor</b> red to green.</p>\n",
    );
    for (k, (title, frames)) in timelapses.iter().enumerate() {
        if frames.is_empty() {
            continue;
        }
        html += &format!("<h2>{title} timelapse</h2>\n<p><input type=\"range\" id=\"t{k}\" min=\"0\" max=\"{}\" value=\"0\" style=\"width:600px\"> <span id=\"l{k}\"></span></p>\n<img id=\"i{k}\" class=\"big\">\n<script>(()=>{{const F=[", frames.len() - 1);
        html += &frames.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(",");
        html += &format!("];const t=document.getElementById('t{k}'),i=document.getElementById('i{k}'),l=document.getElementById('l{k}');function s(){{i.src=F[t.value];l.textContent=F[t.value]}}t.oninput=s;s();}})();</script>\n");
    }
    html += "<h2>Maps by Epoch</h2>\n<table><tr><th></th>";
    for e in epochs {
        html += &format!("<th>{e}</th>");
    }
    html += "</tr>\n";
    for f in &fields {
        if !epochs.iter().any(|e| root.join(e).join(format!("{f}.png")).exists()) {
            continue;
        }
        html += &format!("<tr><th>{f}</th>");
        for e in epochs {
            let p = root.join(e).join(format!("{f}.png"));
            if p.exists() {
                html += &format!("<td><img src=\"{e}/{f}.png\" onclick=\"this.classList.toggle('big')\"></td>");
            } else {
                html += "<td></td>";
            }
        }
        html += "</tr>\n";
    }
    html += "</table>\n<h2>Report</h2>\n<pre>";
    html += &report.replace('&', "&amp;").replace('<', "&lt;");
    html += "</pre></body></html>\n";
    std::fs::write(root.join("index.html"), html)
}
