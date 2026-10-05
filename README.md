# facet

A marching-cubes terrain engine in Rust + Bevy 0.19, built for low-poly
first-person games. The terrain is fully editable: dig and build at runtime.

```
cargo run --release            # play the demo
cargo test -p facet            # engine tests
```

**Controls:** click to capture the mouse, Esc to release · WASD / Space / Shift
to move, jump and sprint · F to fly · LMB dig · RMB build a cube (one face toward you; refused if it would overlap you) · wheel for size ·
1–6 to pick a material · G to toggle paint mode.

**Dev flags:** `--seed N`, `--voxel SIZE` (facet scale in meters, default 0.5), `--interp 0..1`
(0 = chunkier facets), `--x/--z` spawn, `--yaw/--pitch`, `--shot out.png`
(screenshot after load, then quit), `--stamp` (with --shot: build two test walls first), `--flat` (flat test world).

## Layout

- `crates/facet`: the engine library (`FacetPlugin`)
  - `field`: chunked density + material samples, the single source of truth
  - `generate`: `Generator` trait; `Hills` (terraced hills, ridges, beaches, caves), `Flat`
  - `mesher`: marching cubes → flat-shaded triangles with one color per face
  - `terrain`: `Terrain` resource; chunk streaming plus meshing on worker threads
  - `query`: `sculpt` brushes, `raycast`, capsule-vs-triangle collision
  - `player`: kinematic first-person controller
  - `atmosphere`: sun, sky and fog tuned for the low-poly look
  - `palette`: material colors (top/side per material)
- `crates/demo`: a sandbox game (tools, HUD, water)

## How a frame works

1. **stream**: chunks within `view_radius` of the `StreamAnchor` that aren't loaded yet get generation tasks.
2. **finish_gen**: finished chunks with a surface are marked dirty.
3. **start_meshing**: dirty chunks are meshed on worker threads, nearest first; edits skip the queue.
4. **finish_mesh**: the new mesh replaces the old one and the chunk's collision triangles are updated. A result is dropped if the chunk was edited again while it was being meshed.
5. **finish_colliders**: only chunks within `collision_distance` (24 m) keep collision triangles on the CPU. When you walk near a chunk, a collision-only rebuild runs for it.

## Masonry (castle walls)

Stone and brick build as masonry blocks. Each block placed is registered as a
*stone* (its box shape lives in `Terrain::stones`), and every density sample it
covers records that stone's id.
- **Joints:** for each masonry triangle, the mesher gathers the stones nearby and
  divides the triangle by which stone each point is nearest to. Distance is
  measured per axis, so stone corners stay square. A strip along every boundary
  becomes grout (`Palette::grout`, `grout_half_width`). T-junctions and corners
  come out right, the lines stay crisp at any voxel size, and digging into a
  wall reveals the joints inside it.
- **Flat faces:** faces pressed against existing masonry count as internal when
  the density is written, so a wall of blocks is one flat surface with no grooves
  along hidden joints.
- **Grid building (default, R toggles "face me"):** blocks snap to a half-block
  lattice, stack flush onto the face you aim at, take the height of an adjacent
  block so courses stay level on rough ground, and refuse to overlap an existing
  block (red preview).
- **Even color:** each stone is one color. `Palette::stone_jitter` adds subtle
  per-stone variation, and `STONE_SHADES` in the demo picks random shades.

Generators, view distance and world height are all in **meters**, so changing
the voxel size changes only how fine the triangles are, never the world's shape.

Each chunk stores 33³ samples, duplicating its +x/+y/+z border, so every chunk
meshes without looking at its neighbours. Edits write to every copy of a sample.
Chunks that are entirely air or entirely rock are stored as a single value.
Chunks you haven't edited are dropped when you walk away and regenerated from
the seed when you return. Edited chunks are kept in memory.
