# facet

A marching-cubes terrain engine in Rust + Bevy 0.19, built for low-poly
first-person games. The terrain is fully editable: dig and build at runtime.

```
cargo run --release            # play the demo
cargo test -p facet            # engine tests
```

**Controls:** click to capture the mouse, Esc to release · WASD / Space / Shift
to move, jump and sprint · Ctrl crouch (in the air: tuck your legs, so a crouch-jump clears ~1.25 blocks) · F to fly · LMB dig · RMB build a stone (one face toward you) · wheel for size ·
1–6 to pick a material · G to toggle paint mode · **Q** sword slash (swings alternate) · **E** claw rake.

**Dev flags:** `--seed N`, `--voxel SIZE` (facet scale in meters, default 0.25), `--interp 0..1`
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

## Level of detail

Chunks are laid out as an octree around the player (`terrain::layout`). A chunk
splits into 8 finer chunks while it's closer than `lod_split` (3) of its own
sizes. At the default 0.25 m voxels that gives:
- 0.25 m detail out to about 48 m
- 0.5 m out to about 96 m
- 1 m out to about 192 m
- 2 m out to the 256 m view edge

Only full-detail chunks keep editable data and collision. A coarse chunk is
generated from every 2^lod-th sample with the edited full-detail samples
beneath it copied in, so builds and digs stay visible from afar. It's meshed
once and the data is dropped. Short skirts on every chunk-boundary edge hide the
hairline cracks where detail levels meet. When you move, the previous layout's
meshes stay on screen until the new layout is built.

## How a frame works

1. **stream**: when the player crosses a chunk, recompute the layout and queue
   any chunks that are missing, nearest first.
2. **finish_gen** and **start_meshing**: full-detail data and meshes, built on
   worker threads. Edits skip the queue.
3. **finish_mesh** and **finish_coarse**: new meshes go into the scene, and
   full-detail chunks update their collision.
4. **finish_colliders**: only chunks within `collision_distance` (24 m) keep
   collision triangles.
5. **retire**: the old layout's meshes are dropped once the new one is ready.

Each chunk stores 33³ samples, duplicating its +x/+y/+z border, so every chunk
meshes without looking at its neighbours. Edits write to every copy of a sample.
Chunks that are entirely air or entirely rock are stored as a single value.
Chunks you haven't edited are dropped when you walk away and regenerated from
the seed when you return. Edited chunks are kept in memory.
