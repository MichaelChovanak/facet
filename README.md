# facet

A marching-cubes terrain engine in Rust + Bevy 0.19, built for low-poly
first-person games. The terrain is fully editable: dig and build at runtime.

```
cargo run --release            # play the demo
cargo test -p facet            # engine tests
```

**Controls:** click to capture the mouse, Esc to release · WASD / Space / Shift
to move, jump and sprint · Ctrl crouch (in the air: tuck your legs, so a crouch-jump clears ~1.25 blocks) · F to fly · LMB dig · RMB build a stone (one face toward you) · wheel for size ·
1–6 to pick a material · G to toggle paint mode · **Q** sword slash (swings alternate) · **E** claw rake · **Tab** draw the sword: the mouse pushes the indicator around the crosshair, **LMB** slashes toward it (or stabs when it has drifted back to the center).

**Dev flags:** `--seed N`, `--voxel SIZE` (facet scale in meters, default 0.25), `--interp 0..1`
(0 = chunkier facets), `--x/--z` spawn, `--yaw/--pitch`, `--shot out.png`
(screenshot after load, then quit), `--stamp` (with --shot: build two test walls and slash them and the ground), `--flat` (flat test world), `--lineup` (villagers + a slime crawling across, for screenshots), `--burst N` (with --shot: N frames 0.2 s apart), `--duel` (a big slime in front of you), `--swing` (scripted sword strikes), `--guard` (walk the indicator around the circle).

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
  - `slash`: sword and claw marks carved into struck surfaces
  - `creature`, `human`, `slime`, `lowpoly`: characters (see below)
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

Generators, view distance and world height are all in **meters**, so changing
the voxel size changes only how fine the triangles are, never the world's shape.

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
much narrower than about one voxel can't show. At the default 0.25 m voxels,
claws read as distinct gouges.

## Ambient occlusion

Each facet gets baked ambient occlusion in the mesher. The density field is
sampled in a wide cone just outside the facet, and enclosed facets are darkened:
the notches between placed stones, the bases of walls and cliffs, and cave walls.
Open terrain is left untouched. Tune it with `Palette::ao_strength` and
`ao_radius`. Every facet is still one flat color.

## Characters

- **Humans** (`human.rs`): built procedurally from faceted parts (`lowpoly.rs`),
  with no art assets. Facets are 5–10 cm, finer than the terrain but in the same
  flat-shaded style. Skin, hair, clothes and height vary per person
  (`HumanLook::random`). The jointed rig (pelvis, torso, head,
  shoulders/elbows, hips/knees) is driven by a walk cycle that blends to a
  breathing, looking-around idle.
- **Slime** (`slime.rs`): the first enemy. Its body is a chain of metaballs
  re-meshed every frame with the same marching cubes as the world, at 10 cm
  cells. It moves one reach at a time:
  1. **Reach:** the body stays planted while a tentacle stretches out until the
     slime is a cone.
  2. **Shift:** the mass flows forward until it's heavy at the tip.
  3. **Gather:** the back drags up to the pinned tip and the slime rounds out
     again. The slime only actually moves during this stage.
  4. **Rest:** a short pause before the next reach.

  Each ball's radius is set from its share of the mass, so the total volume
  stays about constant. Reaches stop short of walls. It's translucent jelly
  with a dark core riding at the center of mass, and it creeps toward the
  player inside 12 m.
- **Movement** (`creature.rs`): shared by both. Creatures wander around a home
  spot, turn to face where they're going, and keep their feet on the terrain
  with raycasts. They step up at most 0.6 m and give up on goals behind walls.

## Combat

Directional melee in the style of Mordhau and Chivalry (`combat.rs`), steered by
the **indicator**.
- **Indicator:** a marker inside a circle around the crosshair. Mouse motion
  pushes it around (`INDICATOR_GAIN`): sideways motion slides it around the
  circle and pushing outward holds it at the rim. To get from one side to the
  other it has to go around or through the middle; it never jumps. It drifts
  back to the center over time (`CENTER_TIME`, 1.2 s), so holding still
  settles it there in about 1.5 s.
- **Slash:** with the sword drawn (Tab), LMB with the indicator outside
  `STAB_RADIUS` (shown yellow) slashes toward it: windup to the opposite side,
  then a release that sweeps across the view, then recovery. Set
  `SWING_FOLLOWS_MOUSE = false` for Mordhau's "attack comes from that side"
  convention.
- **Guard:** while idle the sword is wound up opposite the indicator, ready to
  slash toward it. Indicator up gives a hanging guard with the blade down;
  top-right puts the blade bottom-left. Near the center the sword eases into a
  stab-ready pose, so moving through the middle never flips it. Attacks wind
  up from the current guard and recover back into it.
- **Stab:** with the indicator inside the stab zone (shown red-orange), LMB
  stabs instead: the sword pulls back and thrusts straight out at the
  crosshair.
- **AI:** can call `Combat::attack(indicator)` to attack the same way.
- **Hits:** during the release the blade is swept in sub-steps.
  - `Hittable` creatures it passes through get a `CombatHit`, once per attack.
    Knockback pushes away from the attacker plus the sideways part of a slash.
  - The first terrain it meets is carved (a sword mark along a slash, a
    puncture for a stab), and the blade bounces off.
- **Reactions:** slimes squash, get knocked back and lose HP (3 × size). At
  zero they burst, splitting into two smaller slimes if they're big enough.
  Villagers get knocked back and flee for 4 s.

Demo: `spawn_creatures` places 5 villagers and 3 slimes. `--lineup` places
three still villagers facing the camera plus a slime, for screenshots.
