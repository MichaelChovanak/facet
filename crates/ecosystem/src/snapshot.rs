//! Snapshots (epochs R4): the Shaping's result saved to disk, keyed by
//! the seed, the sea level, the terrain source and the tuning of the
//! Landform and the Shaping. A run whose key matches loads it instead of
//! shaping again, so tuning the Present never redoes the Shaping.
//!
//! The file is a little-endian dump of every Column (Bedrock, Layers,
//! water, Flow, level, water kind) and the Shaping's report, deflated.
//! Light, Warmth and Moisture are not saved: the Present derives them.

use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::epochs::ShapingReport;
use crate::ground::{Ground, MAX_LAYERS, Stack, WaterKind};
use crate::tuning::{Fnv, Through, Tuning};

/// Bumped whenever the simulation changes what a Snapshot means.
pub const FORMAT: u32 = 3;
const MAGIC: &[u8; 8] = b"LIVSNAP\0";

/// The key of the Shaping for these inputs.
pub fn key(seed: u32, sea_level: f32, source: &str, tuning: &Tuning) -> u64 {
    let mut h = Fnv::new();
    h.write(&FORMAT.to_le_bytes());
    h.write(&seed.to_le_bytes());
    h.write(&sea_level.to_bits().to_le_bytes());
    h.write(source.as_bytes());
    h.write(&tuning.key(Through::Shaping).to_le_bytes());
    h.finish()
}

pub fn file_name(seed: u32, key: u64) -> String {
    format!("shaping-{seed}-{key:016x}.snap")
}

pub fn put_f32s(w: &mut impl Write, v: &[f32]) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(v.len() * 4);
    for x in v {
        buf.extend_from_slice(&x.to_le_bytes());
    }
    w.write_all(&buf)
}

pub fn get_f32s(r: &mut impl Read, len: usize) -> std::io::Result<Vec<f32>> {
    let mut buf = vec![0u8; len * 4];
    r.read_exact(&mut buf)?;
    Ok(buf.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

/// Every Column's saved state (Bedrock, water, Flow, level, rain, Layers,
/// water kind), for this and the Greening's Snapshot.
pub fn put_columns(w: &mut impl Write, g: &Ground) -> std::io::Result<()> {
    for field in [&g.bedrock, &g.water, &g.flow, &g.level, &g.rain] {
        put_f32s(w, field)?;
    }
    let mut bytes = Vec::with_capacity(g.len() * (1 + MAX_LAYERS * 5 + 1));
    for (s, k) in g.stack.iter().zip(&g.water_kind) {
        bytes.push(s.n);
        bytes.extend_from_slice(&s.kind);
        for t in &s.thick {
            bytes.extend_from_slice(&t.to_le_bytes());
        }
        bytes.push(*k as u8);
    }
    w.write_all(&bytes)
}

/// Read what [`put_columns`] wrote into a Ground of `n` × `n` Columns with
/// (cell, origin, sea level) `head`; Light, Warmth and Moisture are left for
/// the caller to derive.
pub fn get_columns(r: &mut impl Read, n: usize, head: [f32; 3]) -> Option<Ground> {
    let len = n * n;
    let mut fields: Vec<Vec<f32>> = Vec::new();
    for _ in 0..5 {
        fields.push(get_f32s(r, len).ok()?);
    }
    let mut bytes = vec![0u8; len * (1 + MAX_LAYERS * 5 + 1)];
    r.read_exact(&mut bytes).ok()?;
    let mut stack = Vec::with_capacity(len);
    let mut kinds = Vec::with_capacity(len);
    for rec in bytes.as_chunks::<{ 1 + MAX_LAYERS * 5 + 1 }>().0 {
        let mut s = Stack { n: rec[0], ..Stack::default() };
        s.kind.copy_from_slice(&rec[1..1 + MAX_LAYERS]);
        for (k, t) in s.thick.iter_mut().enumerate() {
            let o = 1 + MAX_LAYERS + k * 4;
            *t = f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]);
        }
        stack.push(s);
        kinds.push(WaterKind::from_u8(rec[1 + MAX_LAYERS * 5]));
    }
    let rain = fields.pop()?;
    let level = fields.pop()?;
    let flow = fields.pop()?;
    let water = fields.pop()?;
    let bedrock = fields.pop()?;
    let height = bedrock.iter().zip(&stack).map(|(b, s)| b + s.total()).collect();
    Some(Ground {
        n,
        cell: head[0],
        origin: head[1],
        sea_level: head[2],
        bedrock,
        stack,
        height,
        water,
        flow,
        level,
        water_kind: kinds,
        rain,
        moisture: vec![0.0; len],
        light: vec![1.0; len],
        warmth: vec![0.0; len],
        cover: vec![0.0; len],
        shade: vec![0.0; len],
    })
}

pub fn save(path: &Path, g: &Ground, report: &ShapingReport) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let file = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        let mut w = DeflateEncoder::new(file, Compression::fast());
        w.write_all(MAGIC)?;
        w.write_all(&FORMAT.to_le_bytes())?;
        w.write_all(&(g.n as u32).to_le_bytes())?;
        put_f32s(&mut w, &[g.cell, g.origin, g.sea_level, report.years, report.seconds])?;
        w.write_all(&report.steps.to_le_bytes())?;
        w.write_all(&[report.settled as u8])?;
        w.write_all(&(report.rates.len() as u32).to_le_bytes())?;
        put_f32s(&mut w, &report.rates)?;
        w.write_all(&(report.window_rates.len() as u32).to_le_bytes())?;
        put_f32s(&mut w, &report.window_rates)?;
        put_columns(&mut w, g)?;
        w.finish()?.flush()?;
    }
    std::fs::rename(tmp, path)
}

/// The Ground and report in a Snapshot, or `None` if it's missing or of
/// another format.
pub fn load(path: &Path) -> Option<(Ground, ShapingReport)> {
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut r = DeflateDecoder::new(file);
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic).ok()?;
    let mut u = [0u8; 4];
    r.read_exact(&mut u).ok()?;
    if &magic != MAGIC || u32::from_le_bytes(u) != FORMAT {
        return None;
    }
    r.read_exact(&mut u).ok()?;
    let n = u32::from_le_bytes(u) as usize;
    let head = get_f32s(&mut r, 5).ok()?;
    r.read_exact(&mut u).ok()?;
    let steps = u32::from_le_bytes(u);
    let mut b = [0u8; 1];
    r.read_exact(&mut b).ok()?;
    r.read_exact(&mut u).ok()?;
    let rates = get_f32s(&mut r, u32::from_le_bytes(u) as usize).ok()?;
    r.read_exact(&mut u).ok()?;
    let window_rates = get_f32s(&mut r, u32::from_le_bytes(u) as usize).ok()?;
    let g = get_columns(&mut r, n, [head[0], head[1], head[2]])?;
    Some((g, ShapingReport { steps, years: head[3], settled: b[0] != 0, rates, window_rates, seconds: head[4] }))
}
