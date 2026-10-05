# facet

A marching-cubes terrain engine in Rust + Bevy 0.19, built for low-poly
first-person games. The terrain is fully editable: dig and build at runtime.

```
cargo run --release            # play the demo
cargo test -p facet            # engine tests
```

**Controls:** click to capture the mouse, Esc to release · WASD / Space / Shift
to move, jump and sprint · F to fly · LMB dig · RMB build a stone (one face toward you) · wheel for size ·
1–6 to pick a material · G to toggle paint mode · **Q** sword slash (swings alternate) · **E** claw rake.

**Dev flags:** `--seed N`, `--voxel SIZE` (facet scale in meters, default 0.5), `--interp 0..1`
(0 = chunkier facets), `--x/--z` spawn, `--yaw/--pitch`, `--shot out.png`
(screenshot after load, then quit), `--stamp` (with --shot: build two test walls and slash them and the ground), `--flat` (flat test world).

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

## Stone building

Stone and brick build as *stones*: upright blocks, one flat face turned toward
you, placed wherever you aim. There's no grid, and blocks may overlap freely; the
only refusal is building into yourself. Each placed block gets a stone id on the
samples it covers.

Stones are simply merged into the terrain. They keep their rounded edges, so
where two meet there's a natural notch.

## Slash marks

`Shape::Slash` (in `slash.rs`) carves strike marks with `Brush::Remove`. A strike
ray-traces to the first solid surface and lays the mark along that surface,
oriented by the swing direction.
- **Sword:** one long, slightly bowed gash.
- **Claws:** parallel raking gouges.

Strokes taper to points at both ends, and their elliptical cross-section sets
width and depth independently. Use `Slash::new(kind, point, normal, swing, size)`
for anything that strikes terrain, whether that's the player or monsters. Marks
much narrower than about one voxel (0.5 m by default) can't show, so claws read
best at `--voxel 0.33`.

## Ambient occlusion

Each facet gets baked ambient occlusion in the mesher. The density field is
sampled in a wide cone just outside the facet, and enclosed facets are darkened:
the notches between placed stones, the bases of walls and cliffs, and cave walls.
Open terrain is left untouched. Tune it with `Palette::ao_strength` and
`ao_radius`. Every facet is still one flat color.

Generators, view distance and world height are all in **meters**, so changing
the voxel size changes only how fine the triangles are, never the world's shape.

Each chunk stores 33³ samples, duplicating its +x/+y/+z border, so every chunk
meshes without looking at its neighbours. Edits write to every copy of a sample.
Chunks that are entirely air or entirely rock are stored as a single value.
Chunks you haven't edited are dropped when you walk away and regenerated from
the seed when you return. Edited chunks are kept in memory.
