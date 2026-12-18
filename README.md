# facet

A marching-cubes terrain engine in Rust + Bevy 0.19, built for low-poly
first-person games. The terrain is fully editable: dig and build at runtime.

```
cargo run --release            # play the demo
cargo test -p facet            # engine tests
```

**Controls:** click to capture the mouse, Esc to release · WASD / Space / Shift
to move, jump and sprint · Ctrl crouch (in the air: tuck your legs, so a crouch-jump clears ~1.25 blocks) · **Left Alt** (or a mouse side button) dodge roll · F to fly · **V** third person · **Q** sword slash (swings alternate) · **E** claw rake · **1–4** the hotbar slot in hand · **Tab** inventory (click a recipe on the left to craft it; click an item, then a hotbar slot, or hover it and press 1–4; click a slot to empty it). The dot in the crosshair ring is your hand. Empty slot: bare fists, **LMB** left / **RMB** right, hold to wind up and release to punch. Hold **LMB** to grip the sword and swing it with the mouse, pull the spear back and release to thrust, or flick to draw the bow. A material in hand builds: **RMB** places a block of it (one face toward you), wheel for size.

**The loop:** you start with nothing but your fists. What your strikes break off goes straight into your inventory (see `inventory` below): punch dirt for dirt, fell a tree for its wood and leaves. Craft weapons from it (or beat an armed villager and take theirs). Building spends what you gathered.

**Dev flags:** `--kit` (start with every weapon and 5000 of stone, dirt, wood and brick; wooden sword and spear in the hotbar), `--slot N` (start holding hotbar slot N), `--inventory` (start with the panel open), `--seed N`, `--voxel SIZE` (facet scale in meters, default 0.25), `--interp 0..1`
(0 = chunkier facets), `--x/--z` spawn, `--yaw/--pitch`, `--shot out.png`
(screenshot after load, then quit; runs without vsync), `--stamp` (with --shot: build two test walls and slash them and the ground), `--flat` (flat test world), `--lineup` (villagers + a slime crawling across, for screenshots), `--burst N` (with --shot: N frames 0.2 s apart), `--duel` (a big slime in front of you), `--swing` / `--sweep` (a level cut, the camera turning with it) / `--thrust` / `--draw` / `--punch` / `--hook` / `--backhand` (scripted sword swing, spear thrust, bow shot, a charged left jab, a right hook, a right backhand), `--trees D` (tree density, 0 = none), `--specimens N` (N trees of one `--species broadleaf|pine|palm`, seeds 1..N, `--age A` years old (default 40), in a row on flat ground `--dist D` m ahead: for judging a tree design against its reference in `art/`; `--ages 5,15,40,90` instead grows tree N at each age), `--model NAME[,NAME..]` (Blender models from `assets/models` in a row on flat ground `--dist D` m ahead, facing you; `--face R` turns them, `--wave` swings their arms), `--fell` (with --shot: chop through the tree under the crosshair), `--bench SECS` (no vsync: stand 3 s, fly ahead for SECS, print frame-time stats), `--bench-slash SECS` (no vsync: slash back and forth across fresh ground at the `--str` given, then print frame-time stats, the costliest `profile` scopes, and any frame over 25 ms), `--str/--dex/--vit/--end/--int/--wis N` (player stats, 10 = average), `--calm` (no hitstop and no screen shake).

More, for particular looks and measurements: `--shot-delay S` / `--shot-every S` (with --shot: seconds before the first frame, default 6, and between --burst frames, default 0.2), `--bench-speed V` (with --bench: flying speed, default 15 m/s), `--bench-horde SECS` (with --seat, and --time to pick the stage: let the horde fill up for 20 s, then time SECS of frames and print the stats and the costliest `profile` scopes), `--empty` (nobody about at the spawn: for portraits), `--goblins` (a lineup of goblins, as `--zoo` is of beasts), `--pummel` (a light side-on blow on every creature each second: hit reactions), `--spike` (with --duel: a training post beside the slime for it to spike at, side-on to the camera), `--spar-str N` (with --spar: the sparring partner's STR), `--gear` (one of every piece of gear, a few of them worn).

A flag the demo doesn't know gets a warning on stderr (the list is gathered from the source at build time, `crates/demo/src/args.rs`, and a test holds this README to it).

## Layout

- `crates/facet`: the engine library (`FacetPlugin`)
  - `field`: chunked density + material samples, the single source of truth
  - `generate`: `Generator` trait; `Hills` (terraced hills, ridges, beaches; no caves), `Flat`
  - `mesher`: marching cubes → flat-shaded triangles with one color per face
  - `terrain`: `Terrain` resource; chunk streaming plus meshing on worker threads
  - `query`: `sculpt` brushes, `raycast`, capsule collision, floating-piece detection after carving
  - `player`: kinematic first-person controller
  - `atmosphere`: sun, sky and fog tuned for the low-poly look
  - `palette`: material colors (top/side per material)
  - `slash`: sword and claw marks carved into struck surfaces
  - `trees`: `Forest`, a generator wrapper growing trees into the density field (see below)
  - `debris`: loose pieces of the world burst into particles
  - `inventory`: items gathered from what you break, weapons, the hotbar (see below)
  - `creature`, `human`, `slime`, `lowpoly`: characters (see below)
  - `model`: Blender-made models (`assets/models/*.glb`) loaded flat-shaded, their bones found by name (see "Models" below)
  - `living`: the living ecosystem in the world: the `Living` generator and `LivingPlugin` (see "Living ecosystem" below)
- `crates/ecosystem`: the living ecosystem's simulation, a plain library with no rendering (see "Living ecosystem" below)
- `crates/demo`: a sandbox game (hotbar and inventory screen in `inventory_ui`, HUD, water)

## Models

Characters, creatures, props, weapons and items can be made in Blender
instead of in code (terrain and trees stay procedural):
- **Building:** `art/subjects/<subject>/model/build.py` builds each one
  with Blender run headless (`art/tools/facet_blender.py`), saves the
  `.blend` and exports a `.glb`. Codex works in `art/` and follows
  `art/AGENTS.md`.
- **Promoting:** once reviewed, the `.glb` is copied into
  `assets/models/`. `assets/models/README.md` is the contract: meters,
  facing -Y in Blender, feet at the origin, solid-color materials, rigid
  parts on named bones, and the 15 humanoid bones.
  `cargo test -p facet model::` checks every promoted model against it.
- **Loading:** `model::spawn_model` loads one, turned to face -Z.
  - **Flat look:** each mesh is split into flat faces colored from its
    materials, with the same per-face jitter as the procedural meshes, on
    one shared matte material.
  - **Joints:** every named node gets a `Joint` (its rest pose, and its
    orientation in the model's axes), and the model a `ModelJoints` index
    by name. Code poses a bone with `joint.posed(turn)`: a turn from rest,
    in the character's own axes, whatever way Blender rolled the bone.
- **Assets:** the demo reads them from the repo's `assets/` wherever it
  runs from.

## Level of detail

Chunks are laid out as an octree around the player (`terrain::layout`). A chunk
splits into 8 finer chunks while it's closer than `lod_split` (3) of its own
sizes. At the default 0.25 m voxels that gives:
- 0.25 m detail out to about 48 m
- 0.5 m out to about 96 m
- 1 m out to about 192 m
- 2 m out to the 256 m view edge

For finer `--voxel` settings the demo adds a coarser ring for each full
halving, so the far grid stays at 2 m for powers of two. For example,
`--voxel 0.03125` uses six levels above the editable grid. This gives about
6 m of full detail, with 1 m chunks. It still costs more to move and edit
at that spacing. The floating-piece limit is measured in samples, so a
large crown can stay suspended after cutting its trunk at fine resolutions.
The default remains 0.25 m.

To compare CPU cost, run `cargo run --release -p facet --example mesh_bench`.
It measures the same planted 8 m cube at four spacings, with generation
outside the timer, and prints a hash of positions, normals and colors.
Each 33-sample row packs its solid corners into a bit mask so the mesher
only visits cells that cross the surface. Collision-only rebuilds skip
shading, and distant meshes skip collision triangles.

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
the notches between placed stones, the bases of walls and cliffs, and the walls of dug tunnels.
Open terrain is left untouched. Tune it with `Palette::ao_strength` and
`ao_radius`. Every facet is still one flat color.

## Trees

Trees are terrain. `trees::Forest` wraps a generator (the demo uses
`Forest::new(Hills::new(seed), TreeConfig { .. })`): it generates the
ground, then writes every tree overlapping the chunk into the same density
samples. This is a union, like `Brush::Add`, in the tree materials
(`mat::BARK`, `PALM_BARK`, `NEEDLES`, three `LEAVES` shades, `FRONDS`).

Because trees are terrain:
- The same marching-cubes mesher draws them, with the same facets and
  baked AO.
- Capsule collision stands you on branches and blocks you at trunks.
  Creatures dropping in look through canopies to find the ground.
- Swords, digging and building carve them like any hillside. Pristine
  chunks regenerate them identically; edited chunks keep the cuts.

- **Placement** (`Scatter`): one jittered candidate per 5.3 m cell, using
  the inner generator's `Generator::ground(x, z)` (height and material, or
  `None` for water). Its chance to grow comes from a forest
  noise, so you get woods, clearings and lone trees. Ground steeper than
  `MAX_SLOPE` stays bare. Each trunk sinks to the lowest ground under it.
  - `TreeConfig::clearings` keeps areas empty (the demo clears 7 m around
    the spawn).
  - `TreeConfig::shore` keeps trees above the water line.
- **Light:** each tree gets a `light` direction: mostly up, leaning down the
  forest's density slope. Trees at a forest edge lean out into the clearing,
  and every limb bends toward that light (`TROPISM`).
- **Species:** palms grow on the beaches and low coastal grass. Inland,
  broadleaf trees give way to pines with altitude, and trees thin out toward
  the snow line.
  - *Broadleaf* (3–12 m, by age: 15% young, 65% mature, 20% old) is grown
    shoot by shoot (`trees/broadleaf.rs`). A leader climbs toward the light
    for the tree's whole life (the trunk). Above a clear stretch it puts out
    a branch most years, round it by the golden angle, each with its own
    vigor, so branches of every age and size come off one trunk; some die
    back to stubs. Branches fork and crowd each other out, and thickness
    follows the pipe model. The thinnest shoots become bushy leaf lobes (a
    core under a dome of puffs) that run together into one crown, darker
    low and lighter on top, bare deep inside its lower half so the branches
    show.
  - *Pine* (10–16 m): a trunk curving gently toward the light under 5–8
    stacked cones of needles.
  - *Palm* (6–9 m): a trunk that curves out toward open sky, with coconuts
    and arching, drooping fronds.
- **Spacing:** no two trees touch, so chopping one trunk always fells a
  whole tree.
  - Every candidate is grown and covered by bounding spheres. A candidate that
    comes within `GAP` (0.6 m) of a higher-ranked candidate (by seed) in its
    own or a neighbouring region doesn't grow.
  - Ranking against all candidates, grown or not, keeps the decision local
    and identical in every region.
  - Forests come out park-like, with a little sky between crowns.
- **Parts:** each tree is a list of `Part`s (tapered limbs, Perlin-lumpy leaf
  ellipsoids, cones), each with bounds. A chunk rasterizes only the parts
  overlapping it, about 1.6 ms for a wooded chunk. Leaf lumps (Perlin) are only evaluated near the leaf surface. Each region's
  parts are grown once and cached.
- **Thin limbs:** every tree comes out of generation as one piece.
  - Limbs (and cone tips) are kept at least `MIN_LIMB` (0.24 m), or ¾ of a
    voxel at coarse LODs. That keeps even diagonal twigs a face-connected
    chain of samples, so they never break into beads.
  - Trees are rasterized one sample past the chunk, and any tree sample with
    no solid face neighbour (a speck slipping off a thin cone rim) isn't
    written at all.
  - A test checks that untouched trees have no loose pieces.

## Floating pieces and debris

After every carve (`Brush::Remove`), `Terrain::drop_floating` flood-fills
each solid piece next to the cut.
- **Connection rule:** pieces connect only through face-sharing samples.
  That matches what the mesher draws: its Bourke table draws samples that
  meet only at an edge or corner as separate blobs.
- **Two tiers:** whether a piece floats and what falls with it are decided
  differently.
  - *Strict, to decide:* only face-sharing samples denser than `SLIVER`
    (~0.1 voxel) carry a connection. Thinner samples draw only a few
    centimetres thick, so a tree falls as soon as it visibly parts.
  - *Loose, to clean up:* once a piece floats, every sliver touching it
    goes with it, at a face, edge or corner, up to `FRINGE_DEPTH` (2)
    samples out. Otherwise the thin skin around its old surface would stay
    drawn as a ghost outline.
- **Crumbs:** after a piece falls, its bounding box (plus 3 samples) is
  swept again, so crumbs that only it held up fall with it.

- A piece that never reaches natural ground (`mat::is_ground`: soil, stone,
  sand, snow) is floating. Examples: the top of a chopped tree, the upper
  half of a wall cut through, a block left hanging.
- A floating piece is removed from the field and queued on
  `Terrain::debris`.
- A flood that reaches ground, unloaded terrain or `MAX_PIECE` samples
  counts as anchored. Natural rock overhangs are never dropped.

`debris.rs` bursts each queued piece into up to 900 tumbling cubes in its
own materials' colors. Bigger pieces get bigger cubes and a stronger burst.
The cubes fall, bounce off the terrain and shrink away within about 2 s.
Try it with `--fell` (chops the tree under the crosshair).

## Dungeon Core

The game: you are a dungeon Core, played mostly through its Avatar (see
`docs/design.md`). `dungeon.rs` and `raid.rs`; the demo's controls are in
`crates/demo/src/dungeon_ui.rs`.

- **Carried or seated** (`dungeon::Core`): one Core entity. Carried
  (`Item::Core`, hotbar 4 at the start) it's hidden and drains 0.55 health
  a second (about 3 minutes from full). Hold it and RMB to seat it: a
  glowing crystal hovers there, heals 1/s and blooms a 14 m **Domain** over
  2.5 s, shown as ~1100 white motes: half hang on the sphere's edge, half
  drift steadily inward and crowd round the Core, so the Domain points the
  way to it. Nothing can be built within 1.5 m of the Core
  (`dungeon::crowds`: walling it in is fine, burying it isn't).
  R at a seated (or loose) Core picks it up again.
- **Absorb**: whatever dies inside the Domain, or within 5 m of the Avatar
  (its **Aura**), flows into the Core as per-species **Essence** (a slime
  10 × its size, a human 20; wisps arc to the Core). Five of a species
  **imprints** it.
- **Mobs** (`dungeon::Mob`, `Brood`): with slimes imprinted, G grows a pale
  mob slime at the seated Core for 10 Essence. Mobs wander the Domain and
  hunt wild slimes and humans inside it; wild slimes go for you and your
  mobs (`Slime::prey`). A fallen mob refunds 75% and regrows after 10 s
  once the Essence is there. Your strikes pass through your own mobs.
- **Raids** (`raid::CallRaid`, N in the demo): heroes in great helms set
  out 42 m off and march on the Core (or on you, if you carry it). They fight
  mobs and you (`Armed::hostile`), cut through walls in the way
  (`Armed::breach`: they slash at the wall until it's open), take the Core
  (held over the thief's head) and run back out. Kill the thief and the Core
  lies loose where it fell; if the thief gets 60 m off, the run is lost.
- **The horde** (`waves.rs`): once the Core is first seated, the run's
  clock starts and wild slimes keep coming, vampire-survivors style. They
  appear 28-38 m out (from the Core, or from you while you carry it), home
  in on the Core from anywhere and bite it (300 health; it heals 1.5/s
  seated). They come 8 a minute at first, 4 more a minute every minute
  (`Waves::rate`), at most 6 alive, plus 3 a minute, up to 40
  (`Waves::cap`), and grow from small to large over ten minutes. Every 75 s a
  special wave comes, in turn: a **swarm** (8 small slimes from one side),
  a **giant** slime (size 2.2), a **raid** (3 heroes). Each comes bigger
  the next time round (+4 slimes, +1 giant, +1 hero). Losing the Core
  clears the horde and starts the clock over. Demo `--time S` starts S
  seconds in. Around 40 slimes the demo still runs above 100 fps.
- **Monsters** (`hunt.rs` picks prey for all of them: wild things go for
  you, the Core's mobs and the Core; the Core's own go for wild things in
  the Domain). Every attack has a tell, and a late sidestep dodges it:
  - **Slimes** (`slime.rs`) shake, then spike.
  - **Wolves** (`beast.rs`): a quick trot; crouch, leap, bite (12). Packs.
  - **Bats** (`beast.rs`): weaving fliers; hang, swoop, climb away (5).
    Fragile, in swarms.
  - **Goblins** (`goblin.rs`): small green humans with crooked wooden clubs
    (the human body and weapon system, scaled down, with a goblin head).
    They run for the Core and club it (the Core is something they can
    strike; you and your mobs can't), fighting you and your mobs on the
    way and clubbing through walls. Killing one drops its club.
  Each is a species the Core can absorb, imprint and grow (slime 5 to
  imprint / 10 to grow, wolf 4 / 18, bat 6 / 8, goblin 5 / 25). The horde
  mixes them in over time (wolves from 1 min, bats from 2, goblins from 3)
  and its special waves cycle: swarm, wolf pack, giant slime, bat cloud,
  goblin band, raid. Demo `--zoo` lines up a wolf, a bat and a goblin.
- **Overseer** (C in the demo, with the Core seated): the camera leaves the
  Avatar (`FirstPerson::idle`: it stands still, still falls and gets hit)
  and flies free inside the Domain sphere.
- **Respawn points** (overseer view): every mob has a point it regrows at
  and goes back to when there's nothing to hunt (`Place::post`; a new
  one's beside the Core), shown as a white outline of the creature
  (through walls) with a faint thread to the mob. The Core has its own
  hotbar (1-4, a kind of creature a slot, replacing the Avatar's while it
  looks on). LMB on a point picks it up into the Core (`dungeon::stash`):
  the mob lives on, but won't regrow if it falls. RMB sets a held point
  down inside the Domain (`dungeon::post`): the mob goes there to wait, or
  regrows there.
- **Shattered**: at zero health, or stolen away, the run is over. For now a
  new Core forms in your hands and Essence and mobs are lost.
- **Demo flags**: `--seat [D]` (start seated D m ahead), `--brood N` (with
  it: N mob slimes), `--raid [N]` (N heroes on their way), `--oversee`
  (start in the overseer view).

## Survivors

`--survivors`: the dungeon Core set aside, to prove the combat is fun and
power scales well (`survivors.rs`; the demo's side is
`crates/demo/src/survivors_ui.rs`). Endless: the run is how far up the
valley you get, and how long you last.

- **A mountain valley** (`generate::Valley`): a winding floor ~32 m across
  running up -Z from the spawn (the way you face), between rock walls too
  steep to walk up (~70°) rising 35-55 m to ridges, snow on the highest.
  Broadleaf and pine on the floor and the ridgetops; no caves.
- **The horde comes down it at you** (`waves.rs` with no Core,
  `waves::Spawn::Valley`): spread across the floor 30-40 m further up the
  valley than you, on the ground, 1.6× the dungeon's crowd (up to 70
  alive), slimes at twice their pace (`waves::Crowd`). Raids are heroes
  marching down the valley to hunt you. Each special wave's leader is an
  `Elite`.
- **Only distance brings monsters** (`waves::Pace::Distance`): nothing
  spawns with time. Every 8 m of new ground owes a group (one more per
  120 m you've come), sent as soon as there's room under the cap. Stand
  still and nothing more comes: clear what's there at your own pace.
  - **The schedule**, each new kind a step up from the last: small slimes
    only at first (0.5-0.85, few big enough to split; all sizes by 200 m);
    rats from 25 m (in twos, 3-4 by 250 m); lone wolves from 90 m, pairs
    from 200, packs of 2-3 from 350; boars from 130 m; bats from 170 m;
    toads from 210 m; goblins from 260 m. Each grows to its full share
    over the next 150 m or so.
  - **Special waves** every 60 m, as big as the distance makes them, in
    their own order (`waves::Special::VALLEY`): a slime swarm (60 m: 6
    small slimes), a rat nest (120 m: 6 rats, led by a big one), a wolf
    pack (180 m: a leader and one more), a giant slime, a boar herd, a bat
    cloud, a goblin band, a raid.
- **Beasts of the valley** (`beast.rs`; demo `--beasts` lines up a wolf, a
  rat, a boar and a toad, `--face R` turns them, `--hunt` lets them at
  you). Each has a tell, and a sidestep after it beats the attack:
  - **Rat**: a wolf in miniature, the gentlest of them. A short crouch, a
    jump up at you with a nip (4), and back down. Teaches the wolf's leap.
  - **Boar**: slow and tough. It hangs back ~5 m, paws the ground with its
    head down (0.75 s), then charges in a straight line well past where you
    stood (16). Between charges it backs off to line up the next.
  - **Toad**: keeps 8 m off (backing away if you close in), swells its
    throat (0.55 s), then lobs a glob of spit (`beast::Spit`, 9) that arcs
    to where you were. Keep moving, or go and get it.
- **Monster levels** (`bestiary.rs`): monsters are a level higher for every
  25 m you've come (so what's ahead is always stronger), and has the player's six stats: each breed's own spread at
  level 1, and its stats per level spread by its leaning. XP is its
  breed's worth, a third more each level.

  | Breed | Level 1 (STR DEX VIT END INT WIS) | Per level | Leans into | XP at level 1 |
  |---|---|---|---|---|
  | Slime | 8 8 3 10 10 10 (×size: VIT, +STR, −DEX) | 1.5 | VIT, END, STR | 1 × size |
  | Rat | 6 15 2 6 10 10 | 1.0 | STR, DEX, VIT | 0.6 |
  | Wolf | 10 14 5 8 10 10 (×size: STR, VIT) | 3.0 | STR, VIT, DEX | 2 × size |
  | Boar | 12 8 8 12 10 10 (×size: STR, VIT) | 2.5 | STR, VIT, END | 3 × size |
  | Bat | 6 18 1 6 10 10 | 2.0 | STR, DEX, VIT | 1 |
  | Toad | 9 9 4 8 10 10 | 2.0 | STR, VIT, DEX, END | 2 |
  | Goblin | 9 13 5 9 10 10 | 2.5 | STR, VIT, END, DEX | 3 |
  | Hero | 12 10 12 10 10 10 | 3.5 | STR, VIT, END, INT | 8 |

  Aim at a monster to see its breed, level and health under the crosshair;
  the top line says what level they are where you stand.
- **Experience**: whatever dies leaves a glowing mote worth what its breed
  and level are worth (an elite 5×). Near enough (2.5 m, more with WIS) and motes fly to
  you; motes dropped together merge.
- **Levels**: each brings three of the six stats to choose from, +3 each
  (the world stops; each card says what it changes, now → after). VIT
  heals what it adds.
- **Gear**: elites drop armour or a charm, the tier rising with time (bark,
  hide, stone, iron); heroes drop what they wore. It's worn at once if it
  beats what's in its slot, else kept (Tab).
- **Off-screen threats**: red marks round the crosshair for what's close to
  the sides and behind; yellow ones where a blow came from.
- **Death** shows the run's summary; click or R to start again (Backspace
  gives up). Nothing is gathered from the world in this game (building and
  crafting are idle, not gone).
- **Demo flags**: `--z -M` (start M m up the valley, where monsters are
  that much stronger), `--time S` (S s into the run), `--level N` (N levels
  to
  choose for at once), `--autopick` (take the first card, restart on death:
  unattended runs), `--bot` (face the nearest foe and slash at it, printing
  the run's progress and frame times), `--march` (the bot walks too: up the
  middle of the valley, turning on what comes within 14 m, jumping when it
  gets nowhere, and leaving a fight where nothing lands for 6 s).

## Sun Gate Island

Run `cargo run --release -- --island --seed 7` from the repository root.
Node.js is needed to sample the plant catalogue on first use. Walk up
the ochre path, pass through Sun Gate and find the matching sun disk in
the hilltop court. The HUD counts visits on foot. Try seed **51** from
the same landing to compare the ridges, shore and vegetation.

- **WASD** moves, **right drag** looks, **left click** carves, **Q**
  fells, **E** sleeps and **M** probes the forest floor. **H** hides
  the HUD. **R** restarts the same seed. **C** restarts with the other
  palette. The jungle controls below also work here.
- **1** shows the island, **2** approaches the gate, **3** looks down
  from above, **4** returns to the beach and **5** overlooks the court.
  **7**, **8** and **9** look across the southern, western and eastern
  tree canopies. Try `--seed 7 --jungle-view 8` or `--seed 51 --jungle-view 9`
  to inspect Blue spires. **F** toggles flight.
  `--jungle-days N` advances the island without felling a tree.

This is a compact, roughly 100 m island on the 25 cm lattice. The whole
island stays loaded. The sea is visual and walking stops at the shore.
Edits and discoveries last for the session. The [island design](docs/island-world.md)
explains what is authored, how the seed establishes a community and
what would need to change for a larger world.

## Authored jungle

Run `cargo run --release -- --jungle --calm` to walk the glade. Omit
`--calm` for the colorful grove. Both start on a trail facing a Jade
crown. **Q** fells it. **E** sleeps until dawn. Try sleeping several
times without moving to watch the stump fork and the gap fill in.

- **WASD** walks, **left Shift** sprints, **Space** jumps and **left
  Ctrl** crouches. Drag with the **right mouse** to look. **F** switches
  to flight, where Space and Ctrl move vertically.
- Face a nearby tree within 5.5 m to see its name, light and reserves.
  **Q** cuts across the trunk above a metre of stump. **Left click**
  carves individual bites under the pointer. Work on one side of the
  trunk to weaken its support. The meter shows the weakest remaining
  cross-section, and a leaning or heavy crown can fail before it hits zero.
- Daylight lasts two real minutes. **E** also accounts for the remaining
  light if you sleep early. **T** skips ahead to nightfall. Mist deepens,
  vision and movement decline and exhaustion forces sleep at midnight.
  Use `--jungle-hour H` to start the clock at a specific hour (6–23).
- **1** returns to the original reference view, **2** walks the inner
  path, **3** flies over the canopy and **4** returns to the trailhead.
  **5** gives a side view of the trailhead. **6** faces the vine palm
  and **7** shows it from the side. **8** looks down at its landing site.
  **9** looks across the jade crown's landing site. Start on a preset
  with `--jungle-view 0|1|2|3|4|5|6|7|8|9|10|11|12`. View 10 faces a Coral
  star just behind the trailhead. **H** hides the HUD.
- **R** starts over. **C** switches planting and starts over. **Esc**
  quits. Edits and days are held in memory for the session.
- `--jungle-days N` fells the trailhead tree and advances N nights.
  Use zero to watch the fall. Combine with `--shot out.png` for a
  screenshot. Views 6 through 8 replay the vine palm. View 10 cuts the
  flower's stem. Views 0 and 11 only advance time. View 12 waits for a
  daughter plant to root before cutting its runner after ten nights.
  For a side-on film strip, add `--jungle-view 5 --fixed 24
  --burst 166` to capture consecutive frames with the HUD hidden.
  In a burst, a multi-day replay waits for the tree and loose litter
  to settle and shows each new morning for at least eleven frames.

The [field botany study](art/subjects/field-botany/notes.md) uses 25 cm
terrain samples. The first run and recipe changes require Node.js on PATH
to sample the plant fields, with no npm dependencies. No Living snapshot
is needed. Each plant has a local marching-cubes field, including the
air-side samples that define its silhouette. Clicks select the visible
surface and carve only that owner. Touching plants keep separate support,
sunlight and water budgets. A sunlight ray credits the topmost leaf's
owner. Wood casts shade. Nearby intact soil supplies water. Growth spends
reserves during sleep. Cut trees can produce new leaders, branches and
foliage. Wildflowers establish on the path and in openings. These rules
run in the jungle and island modes.

### Burial and succession

Press **M** and aim at the soil within a metre of a small plant. The
second line shows that plant's direct light, buried leaf area and
reserves. Try felling the Jade crown at the glade trailhead, then
press **9** and sleep through several mornings to watch the landing area.

A buried leaf earns no direct or diffuse light. Partial cover leaves the
rest of the plant working. Time under cover drains reserves, so uncovering
a plant or letting a thin pile decay can save it. If a mostly buried
plant dies, the site has up to 24 nights for a Coral star seed to settle.
The loose litter must clear and the site needs accessible water, light
and space. The seed still has to germinate and grow.

### Cutting leaves and small plants

**Left click** through a stalk or the base of a leaf in the jungle or
on the island. Each piece that loses support falls with its own motion.
The material inside a soft cut also becomes clippings. The remaining
plant keeps its roots, light budget and reserves.

To replay one cut, run
`cargo run --release -- --jungle --calm --jungle-view 10 --jungle-days 0`.
Omit `--jungle-days 0` to make the cut yourself. Press **E** once to see
the clippings brown and again to see them slump into litter. Rain, mist
and soil moisture then affect how quickly the litter becomes humus.
Woody stem sections follow the slower deadwood cycle.

A Coral star that loses its whole flower head can bloom again. Leave
the base of the stalk rooted and sleep several more times. The same
plant spends its reserves to extend the stalk, form a bud and open
petals. Light, water and burial affect its pace. **M** shows the current
stage when aimed at the soil near the base. A nick in one petal stays
visible on that bloom. Both hand-placed and seed-grown Coral stars can
recover this way.

### Seeds, spores and runners

Two close views in the glade show how new plants establish. Run either
command and sleep with **E**. Aim **M** at the soil to check for nearby
dormant seeds, flower stages and rooted nodes.

```powershell
cargo run --release -- --jungle --calm --jungle-view 11 --seed 7
cargo run --release -- --jungle --calm --jungle-view 12 --seed 7
```

- **View 11** follows a [Coral star from bloom to new seedlings](art/subjects/field-botany/growth/coral-star-seeds.mp4). Blooms
  stay open for a few nights. The petals dry into litter while the seed
  head ripens. Cut the head before release to interrupt seed production.
  Pollination is assumed. Add `--jungle-days 19` to see the next generation.
- **View 12** shows a [jade runner taking root and surviving a cut](art/subjects/field-botany/growth/jade-runner.mp4).
  Watch the stem creep across damp soil.
  Cut the link before a new rosette roots and the detached end drops.
  Cut it afterwards and each rooted section keeps its own water, energy
  and growth. Add `--jungle-days 18` for an automatic cut and recovery.

The island and the glade share the same [seed bank](crates/demo/src/jungle/growth/seeds.rs).
Wind carries light seeds and fern spores. Heavy fruit drops and rolls
downhill. Seeds wait one to three nights before attempting to sprout and
expire after about 20 more nights. Shade, water, substrate, litter and
spacing affect success. Removing a tree changes these conditions. It
no longer places three wildflowers around the stump.

[Seedlings](crates/demo/src/jungle/growth/seedling.rs) extend through
connected samples of an authored form of their own species. They must
mature before reproducing. Each dawn admits up to six new seedlings from
dispersal, with population limits of 250 in the glade and 820 on the island
for this path. A surviving runner can support up to five rooted nodes
before it stops extending. These limits keep overnight work bounded in
the fully resident world.

### Felling and regrowth

Felling splits the field into a trunk and limbs. The solver uses 120 Hz steps, ground impulses, friction and breakable
spring joints. Wood bears the load. Leaves and blooms flex on contact
and transmit limited force. [Compare the palm falls](art/subjects/field-botany/growth/palm-flex.mp4)
or replay the fall with softer leaves.

```powershell
cargo run --release -- --jungle --calm --jungle-view 7 --jungle-days 0 --leaf-stiffness 0.5
```

Values from 0.1 to 5 multiply the foliage restoring strength (default 1).
Lower values let foliage bend more easily. Damping scales with the square
root of stiffness. The [material settings](crates/demo/src/jungle/growth/fall/foliage.rs)
are specific to falling plants and leave tool carving unchanged. During motion
pieces interact with the ground and their joints. They can pass through
other plants, the player and one another. On landing the exact mesh,
orientation and bent fronds stay in place. You can walk on and carve the
resting pieces. Sleep completes any fall under the fade before dawn.

### Overnight water in the jungle

Press **0** for the rocky catchment and **M** to toggle the moisture
probe in any view. Aim the crosshair at terrain. The probe reports the
most recent overnight input, the column's stored water and capacity,
and the amount it received from higher ground, all in millimetres.
A tree's water percentage indicates supply at its roots. A severed
branch instead reports the water it still carries.

Mist contributes 2.5 mm each night. A seven-night cycle adds showers
with the phase selected by `--seed`. Use `--jungle-mist MM` or
`--jungle-rain MM` to set either source to a constant nonnegative depth
per night. This is a water budget updated during sleep. The visible fog
still follows the clock.

The [water model](crates/demo/src/jungle/growth/bed/water.rs) tracks
water in litter, deadwood and the top 25 cm of soil separately on the
25 cm grid. Ground capacities come from the [Living layer table](assets/ecosystem/tuning.ron)
compiled into the game. For example, 25 cm of humus holds up to 150 mm,
topsoil 87.5 mm and gravel 25 mm. Fresh litter holds 100 mm per 25 cm
and deadwood 70 mm. Each material also has a maximum intake per night.
Water that passes through the organic layers can feed soil. Excess runs
downhill to lower neighbors. Water that cannot drain farther leaves the
simulation. Shade slows evaporation. Plants draw on water near their roots,
and dry litter and wood decay more slowly.

View 0 advances the habitat without felling the trailhead tree. Compare
the same site after [16 nights](art/subjects/field-botany/growth/field-botany_render-runoff_v01.png)
or [28 nights](art/subjects/field-botany/growth/field-botany_render-rock-ledge_v01.png).
Use these commands to replay the dry and wet runs.

```powershell
cargo run --release -- --jungle --calm --jungle-view 0 --jungle-days 16 --jungle-mist 0 --jungle-rain 0
cargo run --release -- --jungle --calm --jungle-view 0 --jungle-days 16 --jungle-rain 14
```

### What happens to a cut tree

The stump and crown split the tree's reserves and daylight earnings.
Broken limbs get independent shares by mass. A severed piece can live
for several nights. Leaves lose water and brown from the tips. Wood
close to soil can spend energy to root, with humus giving the best odds.
Successful cuttings keep the fallen trunk and grow an upright shoot.
Digging out the soil underneath a new root can kill it. Look toward a
nearby fallen plant to check water and rooting progress. Each dawn
summarizes the changes.

Brown tissue stays attached until the following dawn. A surviving
plant can shed its dry tips. The detached surface keeps its original
shape and bend at release, then slumps under gravity. Each sample adds
volume where it lands. Loose material packs into heaps and spills down
steep slopes, around standing trunks and over dead branches. These mounds are part of the editable
terrain. Walking, digging and subsequent falls use the raised surface.

Over roughly eight damp nights the litter darkens and compacts. About 18% of the
initial heap depth remains as humus, which supplies water to new roots.
Cuts remove material permanently. The demo uses accelerated decay rates.

Dead plants stop earning energy. Bare branches settle independently
under their own weight. A log presses soft litter down and finds support
on firm soil. The next night the wood enters the terrain field and
remains carvable, including under the litter. After four damp nights in
the bed it starts sinking a 25 cm layer every two damp nights. Its underside breaks down into humus.
Transfer and settling wait if the player is in the way. Stumps can
remain rooted.

[Compare the buried branches after five and ten nights](art/subjects/field-botany/growth/field-botany_render-buried-wood_v01.png).
[Watch the earlier jade crown return to the forest bed](art/subjects/field-botany/growth/jade-forest-bed.mp4).
To watch in person, run the following command. Press **E** to advance
one night at a time. The mounds grow during the first few mornings.
Use `--jungle-days 5`, `10` or `31` for later stages of the same fall.

```powershell
cargo run --release -- --jungle --calm --jungle-view 9 --jungle-days 0 --seed 7
```

[Watch the earlier eight-night survival comparison](art/subjects/field-botany/growth/vine-palm-survival.mp4)
or use these two replays to compare cutting the same palm at sunrise and
after ten hours of daylight. The sunrise cutting runs dry. The afternoon
cutting grows a new leader. `--seed` changes individual rooting vigor
(default 7). The planting stays the same.

```powershell
cargo run --release -- --jungle --calm --jungle-view 8 --jungle-days 8 --seed 7 --jungle-hour 6
cargo run --release -- --jungle --calm --jungle-view 8 --jungle-days 8 --seed 7 --jungle-hour 16
```

The support, impact and growth rules are tuned for this game. Run all
jungle tests including the authored examples with
`cargo test --release -p demo --bin demo jungle -- --include-ignored`.

## Living ecosystem

The engine layer from `docs/design/ecosystem/` (start with its
`HANDOFF.md`): a bounded Living map, 2 km square around the origin, whose
ground is shaped by water before anything lives on it. Slice 0 builds the
Ground, the Landform and the Shaping; slice 1 grows plants on it (the
Greening). The Flora and Genome specs were drafted while building slice 1
and are provisional until reviewed (decisions C11).

- `crates/ecosystem` simulates it with no Bevy dependency, deterministic
  per seed. The Ground is a 2 m grid of Columns, each a stack of soil
  Layers (Subsoil, Topsoil, Humus, Litter, Sand, Gravel, Snow) on Bedrock,
  with its water, Flow, Moisture, Light and Warmth. The World history runs
  in Epochs: the Landform fills the Columns from `Hills`; the Shaping runs
  rain, runoff (priority-flood routing, so basins fill into flat Lakes),
  erosion, deposition and slumping in 10-Year Steps until the ground
  Settles, and is saved as a Snapshot (`target/living/`) reused while the
  seed and the Landform and Shaping tuning stay the same; the Greening
  then grows plants on it for 300 Years or more (Flora: five Forms, Grass
  Swards and single Flowers, Bushes, Trees and Vines that climb the Trees
  beside them, decision D16, competing for Light, water, soil and Warmth,
  seeding, burning and dropping Litter; Genome: ten Dials per plant, five
  that set how it lives and five markers (hue, crown, branching, droop,
  bark) that only set how it looks, inherited and mutated, so Species
  split from an authored starting palette of variants, decision D14),
  saved as its own Snapshot;
  the Present then runs Seasons of water and soil building on the frozen
  ground, and a Year of plants (no Mutation) after each Year's last Season.
- Every number is in `assets/ecosystem/tuning.ron`, named as in the
  design's `tuning.md`. The game reloads it when it changes: Present values
  apply at once, a Landform or Shaping value reshapes the world on a worker
  thread and swaps it in.
- `facet::living::Living` is the generator: inside the map, voxels come
  from the Columns, each sample with the material of the Layer at its depth
  (new materials `SUBSOIL`, `HUMUS`, `LITTER`, `GRAVEL`; Topsoil is `SOIL`,
  Bedrock `STONE`), so a dig shows the Layers; outside it is `Hills`, and
  the two blend over the map's last 64 m. `LivingPlugin` draws Rivers,
  Streams and Lakes as water surfaces at their own heights (a Lake across
  its whole basin, shallow rim included, with a skirt that runs under the
  shore so the water meets the ground; only within the terrain's view
  distance, and not in the edge band), drapes a field
  overlay over the ground, runs the Present on a worker thread and
  regenerates chunks whose surface Layer changed. The generator is wrapped
  in a `Forest` whose trees are the Flora's plants (`TreeConfig::planted`),
  each drawn by its archetype's grower (`trees::archetypes`: grass tufts,
  flowers with a disc, globe or spike head, bushes as spiky rosettes,
  mounds or ferns, trees as spires, domes, weeping domes, flat-topped
  umbrellas on buttresses or fronded columns, vines coiling up their host
  tree and hanging strands from its crown, or creeping), shaped by its
  crown, branching and droop Dials and coloured by its hue, wax, bloom and
  bark Dials from 64 leaf, 16 bloom and 8 bark materials (`trees::Look`,
  colours from `plant_colors` in the tuning); a plant is regrown only when
  its drawn height steps to a new one of `drawn_sizes`, and the tree
  regions that changed are handed back through `TreeConfig::stale`. Grass
  tints the surface in its Species' hue (`GRASS_TINT`) and grows a tuft on
  a share (`grass_tufts`) of its Columns; grass and vines never crowd out
  another plant. Topsoil with no grass shows as `BARE_SOIL`.
  Changes are matched against loaded chunk columns at the selected voxel
  spacing. Unloaded areas read the latest Ground and Flora when they load.

**Demo flags:** `--living` opens the observer world (no Core, raids or
waves; the first run of a seed shapes it, about a minute and a half, then
the Snapshot loads in a second; the Greening adds about a minute and a
half more, then loads from its own Snapshot).
`--living-epoch landform|shaping|greening|present` opens it on that
Epoch's result (landform: unshaped; shaping: shaped and bare; greening:
grown, with the Present paused; present, the default: grown, with the
Present running; `--living-greening-years G` caps the Greening at G Years,
sharing its Snapshot with `--living-shape`). `--overlay NAME`
starts with a field draped over the ground (moisture, soil-depth, light,
warmth, flow, water, height, relief, shade, cover, or the plant maps
species, forms, canopy, vigor); `--living-speed S` sets
Seasons per second (4); `--living-tuning PATH` reads another tuning file.
You watch as a free-flying observer with no body, hands or hotbar,
starting `--living-height H` meters (40) above the ground: **WASD** fly,
**Space**/**Ctrl** up and down, **Shift** faster, the mouse wheel scales the
flying speed (30 m/s to start), **F** lands to walk and **F** again flies.
Keys: **O** cycles the overlay, **U** describes the Column under the
crosshair (and its plant: Species and ancestry, age, height, vigor and
what limits it), **L** drops test Litter there (it turns into Humus over the
Years), **[** and **]** slow and speed the Present, **Y** pauses it.
`--plant-gallery` instead opens flat ground with every founder variant of
the plants (tuning `variants`) at full height, one row per Form (grass,
flowers, bushes, vines on host trees, trees), each followed by
`--gallery-extra N` (1) copies with their shape and colour Dials drifted,
for judging how distinct the archetypes look.

Headless, with no window:

```
cargo run --release -- --living-shape out/ --seed 7   # every Epoch's maps, a timelapse, a report
cargo run --release -- --living-check                 # the slice 0 acceptance checks on 3 seeds
cargo run --release -- --living-check-flora           # the slice 1 (plants) checks on 3 seeds
```

`--living-shape DIR` writes `landform/`, `shaping/`, `greening/` and `present/` (a PNG
of every field, north up, one pixel per Column, plus `change.png`: ground
worn down in red, built up in blue), `shaping/frames/` (the Shaping as a
timelapse, `--living-frames N`, 24), `report.txt`, and `index.html`, which
lays the Epochs side by side to judge each one; `greening/` adds the plant
maps (species, forms, canopy, vigor) and `greening/frames/` the Species
timelapse, and the report lists every Species. The Greening runs until
Settled, or `--living-greening-years G` Years. `--living-years Y` runs
the Present Y Years first (10); `--living-fresh` ignores the Snapshots.
`--living-check` and `--living-check-flora` print PASS or FAIL for each
acceptance check of slice 0 and slice 1 in
`docs/design/ecosystem/roadmap.md`.

## Repeatable and windowless runs

`crates/demo/src/headless.rs`. Two flags, for any of the games:

- `--fixed HZ`: every frame moves the game on by exactly 1/HZ s, however
  long the frame really took. The terrain waits each frame for the
  full-detail chunks, meshes and collision it asked for
  (`TerrainConfig::blocking`), and the schedules run on one thread. With
  the same flags and the same hands at the controls (a bot, a scripted
  strike), two runs go the same way step for step. Played by hand it is
  the normal game at a locked step (so at 60 with vsync on a 60 Hz
  screen).
- `--headless`: the same, with no window and no renderer, stepped as fast
  as the machine goes (`--fixed` sets the rate, 60 by default; `--secs S`
  is how many game seconds to run, 60 by default). The same plugins and
  systems run; meshes, cameras and UI nodes are made and never drawn.
  `--profile` adds where the time went, by the engine's `profile` scopes.

```
cargo run -- --survivors --headless --bot --march --autopick --secs 300
```

It prints a line every 10 game seconds and ends with a summary and a
`digest` of where the player, the run and every living thing ended up. Two
runs that went the same way print the same digest: a changed digest after
a change to the code means the game plays differently. A five-minute
Survivors run takes about half a minute in a dev build.

Nothing reads the keyboard or mouse in these runs. The player is driven
through two fields, which are what any other driver (a test, an agent)
would set too: `FirstPerson::script` (`player::Moves`: walk, jump, sprint,
crouch, with `yaw` and `pitch` set directly) and `Combat::script` (the
hand's mouse travel and buttons).

## Inventory

`inventory.rs`: what a wielder carries (`Inventory`, a component: the player has one).

- **Density** (`mat::density`, soil = 1): how packed a material is. Foliage 0.1, thatch 0.15, snow 0.3, wood and bark 0.8, sand 0.9, packed earth 1.2, brick 2, stone 2.5.
  - **Toughness:** `mat::give` (1/√density, clamped 0.6–1.7) is how much of a blow a material gives way to. `sculpt` grows or shrinks a carve by `Shape::thickness` × (give − 1) per sample, so the same strike tears ~5× as much out of leaves as soil and ~¼ as much out of stone, and a weak blow barely marks rock. Strength still scales the blow, so high STR breaks anything. Thatch walls go down easily; stone and brick hold.
- **Build cost:** a block of anything costs `mat::BUILT` (0.25) a sample it fills: **16 for a 1 m block**. Dirt builds as packed earth (`mat::EARTH`), leaves as thatch (`mat::THATCH`), wood as planks, stone as cut stone, so nothing you build is the same material as the wild world.
- **Yield** (`mat::yield_of`): built things give back exactly what they cost (no gathering for free by building and breaking). The wild world gives more, the denser the richer, a sample: stone 0.8, soil 0.75, trunks 0.5, leaves 0.02. At STR 10 a 1 m block's worth takes about 3 wooden-sword slashes of soil or trunk, 5 of stone (4 steel), or ~20 charged punches of soil or stone. A felled tree gives ~85 Wood (5 blocks of planks) and ~160 Leaves (10 of thatch): leaves are still the plentiful early stuff, just not hundreds of walls a tree. (`cargo test --release -p facet -- --ignored economy_census tree_materials --nocapture` prints these.)
- **Items:** materials (Wood, Leaves, Dirt, Stone, Sand, Snow, Brick) counted so a 1 m block is 16, and weapons (Sword, Spear, Bow). Bark and planks give Wood, foliage and thatch Leaves, soil and packed earth Dirt, rock and cut stone Stone.
- **Gathering:** `Combat::step` sets `Terrain::sculptor` to its owner while it runs, so everything that step carves, and every piece that falls because of it, is stamped with who broke it (`Debris::by`). `debris` reports each owned piece as a `Broken` message and `gather` adds it to the owner's inventory (a `Gathered` message per item, for pickup notices). A felled treetop is all yours: its wood and leaves at once. Armed villagers carve too, but have no inventory.
- **Loot:** every `CombatHit` carries `by`, the striker. Land the blow that beats an armed human and its weapon goes into your inventory.
- **Wooden weapons:** a wooden sword (6 wood) and wooden spear (8 wood) are branches: the same moves as steel (`combat::Grade::Wood`), ×0.6 damage and ×0.85 marks, drawn as a crooked stick and a long pole whittled to a point. They're the first thing to craft.
- **Bite** (`Grade::bite`, `Terrain::bite`, `mat::give_to`): how much of a tough material's resistance a blow cuts through. Bare fists 0, wood 0.5, steel 0.8. Soft stuff carves the same either way; on stone at STR 10 a wooden-sword slash breaks ~4× what a charged punch does (steel ~5×).
- **Crafting:** `RECIPES` (wooden sword: 6 wood; wooden spear: 8 wood; sword: 24 stone + 6 wood; spear: 20 wood + 8 stone; bow: 16 wood + 12 leaves; 16 brick, a block's worth: 24 dirt). `Inventory::craftable` lists the ones you have enough for and `craft` spends the materials. The demo's panel shows only those, in a column down the left; click one to make it.
- **Hotbar:** `HOTBAR` (4) slots, each empty (bare fists) or holding an item, one slot per item; `selected` is the one in hand. An item that runs out leaves the inventory and the hotbar.
- **Demo:** the hotbar is always shown; Tab opens the panel and frees the mouse (`player::CursorFree` stops clicks capturing it). A material in hand turns combat off and builds instead; a block costs the samples it actually fills (`Terrain::filled`), and can't be placed with less than its size's worth.

## Stats and health

`stats.rs` gives the player and creatures six stats (10 is average, where
every multiplier is 1; `Stats::new` sets STR, DEX and VIT and leaves the
rest average):

| Stat | Effect | Per point |
|---|---|---|
| **STR** | damage dealt (`Stats::might`), size and depth of weapon marks in terrain and trees (`Stats::carve`) | +7% damage, +4% mark size |
| **DEX** | movement speed (`Stats::speed`), jump takeoff (`Stats::jump`) | +3% speed, +2% takeoff (~4% height) |
| **VIT** | max health (`Stats::max_health`) | 10 health |
| **END** | natural armour, soaking blows like worn armour (`Stats::armor`), and health regained a second (`Stats::regen`) | 2 armour, 0.2 health/s (above 10) |
| **INT** | how far blows reach: a slash's or punch's force, a spear's thrust, an arrow's flight (`Stats::extent`) | +4% reach |
| **WIS** | experience gained and how far off experience comes to you, in the survivors game (`Stats::learning`, `Stats::pickup`) | +5% XP, +8% pickup range |

How stats reach the game:
- **No special cases:** `apply_stats` feeds stats into what already exists
  every frame:
  - `Combat::power`, `Combat::carve` and `Combat::extent` (the player's
    resource, and each armed human's own)
  - `FirstPerson::speed_scale` and `jump_scale`
  - `Creature::agility`
  - `Health::max`, which keeps the same share of health when VIT changes
- **Damage:** every `CombatHit` on something with `Health` subtracts its
  `damage` in `PostUpdate` (`DamageSet`), after every system that strikes
  has run. At zero it sends `Died` once.
- **Invulnerable things:** anything without `Health` (the training dummy)
  can't be hurt, and nor can anything while its `Health::immune` lasts (a dodge roll's i-frames).
- **Dying:**
  - Slimes burst into green particles and split if they're big enough.
  - Humans burst into particles of their own boots, pants, shirt and skin
    colors (`debris::Burst`).
  - The demo respawns the player at the spawn point, healed.

**INT projects the slash.** A sword's reach is its length × `extent`
(`Combat::reach`): 1 m at INT 10, 1.4 m at INT 20, 4.6 m at INT 100. STR
makes the same slash hit harder and carve a wider, deeper groove.
- **Aim ray:** while gripped, the slash's force flies out along the line
  from the eye through the hand dot (`Combat::aim_ray`), so it lands where
  the dot is on screen. The demo keeps `Combat::dot_scale` matched to
  where it draws the dot. While engaged the camera still turns at 0.35×,
  so most of a swing's sweep across the world comes from the view turning
  with the dot.
- **Falloff:** full strength out to the reach (measured from the hand),
  then weakening linearly to nothing over `Combat::fade` (0.5 m + half the
  reach). The force flies at `WAVE_SPEED` (30 m/s); hits and cuts land
  once it has got there.
- **Groove:** where the aim ray meets terrain in range, the slash ploughs a
  groove that follows the dot (`Stroke`, chained `Shape::Groove`
  stretches). Its width ramps from narrow as the swing sets off (over the
  first `GROOVE_RAMP` radians the aim turns after the grip) up to the full
  STR width (`GROOVE_HALF_WIDTH` × carve), so whatever the swing reaches
  mid-way is cut full width. Its depth follows the strength at
  that distance. On release, or when the ray leaves the terrain or its
  range, it runs on `GROOVE_TAIL` half-widths, tapering to a point.
- **Cut angle:** the groove is driven in along the force's flight (from
  the steel's tip to the hit), not straight down: struck from above it
  digs down, swept low across the ground it scoops a long shallow slit,
  its entry face toward you. Only the half of the cross-section the force
  drove into is cut. Up close, where the tip is beside the hit or already
  past it (standing against a trunk), the cut leans on the aim direction
  instead, which always enters the surface. There's no minimum range.
- **Hits:** what the aim ray sweeps across is hit, weaker with distance.
  The steel itself still hits what it passes at full strength.
- **Bounce:** the steel bounces off terrain only when no groove is under
  way; while the force ploughs, the blade cuts on through.
- **Aim ring:** `aim_marker` draws a ring where the aim ray meets a
  surface within range, at the groove's full width, fainter as the force
  weakens.
- **Force:** `slash_trails` draws one thin white line a slash
  (`SlashTrail`, one a grip) along the whole way it sweeps, where the force
  lands (the first surface the aim ray meets, or its range, so it shows
  how far INT reaches). Each bit shows once the force has flown there from
  the steel's tip and stays while the slash goes on (up to half a
  second); once the slash ends the line thins away, oldest end first. Drawn
  facing the camera, pointed at both ends; thicker with STR.
- **Spray:** every carve queues the material it cut away
  (`Terrain::carved`). It bursts out as particles in its own colors, so a
  big crater throws a spray of dirt and grass, and a dig does too.

**Fists** (key 4). LMB throws the left fist, RMB the right; each works
like the spear (`fists_step`):
- **Charge:** hold to store strength. The fist winds back as it charges,
  full after `FIST_CHARGE_TIME` (0.9 s); a tap has `FIST_TAP` (40%). Stored
  strength scales damage, and a full charge carries the punch 25% further
  (`FIST_CHARGE_REACH`) and counts as a technique hit.
- **The dot picks the punch** at release (`Combat::punch_kind`; the ring
  turns orange once it's out):
  - **Jab** (dot inside the ring): straight out at the crosshair. The
    longest reach (`JAB_REACH` 1.15×), the least damage (`JAB_DAMAGE` 0.5 ×
    a sword blow), and only the first thing on its line is hit. In terrain
    it knocks a small round dent (`FIST_CRATER` 0.17 m × carve × strength).
  - **Hook** (dot out across the body, e.g. right fist with the dot left)
    and **backhand** (dot out on the fist's own side): the fist swings
    round in an arc toward the dot. Its force sweeps a cone ±`HOOK_SPREAD`
    (43°) across the crosshair: everything in it is hit hardest
    (`HOOK_DAMAGE` 0.85) and knocked along the sweep, and ground it crosses
    is scooped out in an arc. It has the shortest reach (`HOOK_REACH`
    0.8×, just past the fist). A backhand is the same blow; only the
    fist's path differs (it crosses the body first, then sweeps out). A dot
    pulled up or down is a hook in that direction.
- **Reach:** from `FIST_REACH` 0.9 m from the eye at INT 10, so you have to
  be right in front of the target. INT projects it like a slash
  (×`extent`), then it fades over 0.2 m + 0.3 × reach.
- **Body:** both arms reach their fists (`fist_pose`, `solve_arm_to`), and a
  punch turns that shoulder into it.

**Built for high STR.** A STR 1000 groove stretch is about a million
samples, so the carve path is built for it:
- `sculpt` works chunk by chunk on the chunks' own arrays (no lookup per
  sample), skips chunks of plain air and air that can't get emptier, uses
  a tight box around a groove, and spreads big edits over all cores.
- The floating check pre-scans chunk arrays for candidate samples (solid,
  not ground) instead of probing every sample in the box.
- At most `CUTS_PER_FRAME` (2) slash cuts land per frame; a groove's tail
  spreads over the next frames.
- Particles share a budget (`MAX_LIVE`, 2500): as it fills, bursts thin
  into fewer, bigger cubes. Landing checks read one sample, not eight.
- `profile` scopes (`let _t = profile::scope("name")`) time the main
  systems for `--bench-slash`; they cost one atomic load when off.

Who has what:
- **Player:** the demo's `--str/--dex/--vit/--end/--int/--wis N` flags. The HUD shows a health
  bar (flashing when hit) and the stats.
- **Villagers:** average stats (100 health).
- **Armed villagers:** STR 13, DEX 10, VIT 12.
- **Slimes:** stats by size (`slime_stats`). Bigger slimes hit harder and
  take more killing but slither slower. A size-1 slime is STR 10, DEX 10,
  VIT 4: 40 health, three blows from an average fighter.
- **Slime bites:** a slime right up against the player bites every 1.2 s
  for 8 × its might, knocking them back.

## Characters

- **Humans** (`human.rs`): built procedurally from faceted parts (`lowpoly.rs`),
  with no art assets. Facets are 5–10 cm, finer than the terrain but in the same
  flat-shaded style. Skin, hair, clothes and height vary per person
  (`HumanLook::random`). The jointed rig (pelvis, torso, head,
  shoulders/elbows, hips/knees) is driven by a walk cycle that blends to a
  breathing, looking-around idle.
- **Build:** athletic "heroic" proportions with modeled muscles: quads (with
  the teardrop above the knee on the inside), hamstrings, calves and shins;
  biceps, triceps and forearms; pecs, traps, lats and rounded glutes. The
  thighs start inside the pelvis so the legs grow out of the hips. A
  wrap-around belt, wristbands and boots. Standing, they take a natural
  stance (`STANCE_*`): feet about 6 cm wider each, knees softly bent over
  the toes, pelvis lowered to keep the feet planted; it blends out into the
  walk cycle. Armed humans fighting (`Armed::fight`, eased in while a foe is
  in reach) drop into a fighting stance (`FIGHT_*`): about twice as wide
  and low. Footwork: every strike carries a step (`StrikeDef::step`) that
  follows its cut: left-to-right steps right, overheads step in, rising
  cuts step back, diagonals step diagonally, spear thrusts lunge. Between strikes
  they reposition so the next step lands at the standoff. They keep facing
  the foe while stepping (`Creature::strafing`). Each step is one foot
  (`Step::foot`: the side the cut travels toward, else the right) while the
  other stays planted on the ground. Feet are tracked per human
  (`step_feet`) and placed with two-bone leg IK (`Leg::reach`), and the
  hips sink as the stance opens. The stepping foot lands half a step past
  its spot, so the stance stays staggered. A foot left too far behind
  (`GATHER_AT`) or crossed over is gathered back between strikes.
  Torso and limbs are muscled tubes
  (below), built per side so inner and outer muscles sit correctly.
- **Headgear** (`Headgear`) instead of faces. Villagers wear one of:
  - `KnightHelm`: a faceted steel great helm with an eye slit, a ridge down
    the front, breathing holes and brass trim.
  - `RiceHat`: a woven straw cone (alternating shades read as weaving) over a
    black head shrouded in fog. 64 translucent black motes (`ShroudMote`)
    orbit, rise and pulse around it every frame (`drift_shroud`), some
    trailing below the brim.
  - `Face`: the bare sculpted face, kept for reference. A head tube
    (cheekbones, brow ridge, back of the skull) plus flat-planed solids for a
    jaw and a wedge nose; almond eyes with colored irises
    (`HumanLook::eyes`), lids, brows, ears, lips and a hair cap.

  **Muscled tubes** (`MeshBuilder::limb` + `Bulge`, `lowpoly.rs`): one
  continuous surface of rings along a spine. Its cross-section follows a
  radius profile (squashed front-to-back for a torso), and each `Bulge` swells
  it over part of the length (start, peak, end), facing one direction, spread
  some angle around. Muscles blend into each other without the creases that
  overlapping blobs leave. Color can change by position along the length
  (sleeves, wristbands), or also by which way each face faces
  (`MeshBuilder::limb_painted`: a lizard's pale belly down the front).
  `Tube::point` finds a point on the surface.
  **Swept tubes** (`MeshBuilder::sweep`) run the same faceted rings along a
  smooth curve through a list of points (a Catmull-Rom spline,
  `lowpoly::spline_point`), for tails and curving horns.
  **Flat-planed solids** (`MeshBuilder::band`) join two outlines with flat
  faces, for hard forms such as a jaw or a nose.
  **Lizardfolk** (`Build::Lizard`, `art/subjects/lizardfolk`) are the human
  frame built heavier, with a boxy flat-topped snout, curved ivory horns,
  a pale banded belly and throat, clawed hands and three-toed feet, and a
  thick swept tail, pale underneath and crested, resting its tip on the
  ground.

  Demo: `--styles` lines five villagers up facing the camera; `--face R` turns
  them R radians to show the side, `--dist D` stands them D m away (e.g. 1.1
  for heads), `--headgear helm|ricehat|face` picks their headgear.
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

Ported from ABYSS, an earlier first-person prototype (`combat.rs`). You hold
the weapon in a hand you steer with the mouse.
- **Impact** (`impact.rs`): blows land with weight.
  - **Hitstop:** when your blow lands the world slows to 10%
    (`Time<Virtual>`) for 35 ms, +20 ms for a crit, +15 ms for a technique,
    60 ms for a kill. Only the world: you keep walking and looking at full
    speed (`player::own_dt`), so a stop never feels like a dropped frame.
    Hits close together take the longest stop asked for, not the sum, and
    after one the next waits 0.2 s (kills excepted), so a crowd can't chain
    them into a stutter. Being hurt shakes but doesn't stop. It's timed in
    real time, which `--fixed` / `--headless` step exactly, so runs still
    repeat. The HUD's fps counter is real frames, not game time.
  - **Screen shake:** blows given and taken add trauma (0-1, fading 1.6 a
    second); the camera turns by trauma² times a smooth wobble, so a light
    hit nudges it and a big one rattles it. Only the camera moves: you
    still wield from the eye, so shake never throws your aim.
  - `--calm` turns both off (`Feel::calm`).
- **Dodge roll** (`player::Roll`, Left Alt or a mouse side button): on the
  ground, a 0.38 s burst along the way you're moving (straight back if
  you aren't), about 4 m, faster with DEX; the camera dips through it.
  For its first 0.28 s nothing hurts you or knocks you back
  (`Health::immune`), so a roll through a lunge or a charge beats it. The
  next can start 0.35 s after one ends.
- **Hand:** the dot inside the crosshair ring is the hand's offset in camera
  space (`Combat::hand_offset`). Mouse motion moves it (`HAND_SENSITIVITY`,
  in 6 sub-steps per frame), and a spring pulls it back past the weapon's
  radius. While a weapon is engaged (gripped, charging or drawing) the camera
  turns at only `ENGAGED_LOOK_SCALE` (35%), so mouse travel goes into the
  hand. A and D also drift the elbow.
- **Weapons:** whatever is in the hotbar slot in hand (`inventory`); an empty slot is bare fists.
- **Player body** (`human::PlayerBody`): the player is a knight. Its
  body is a human that follows the player and is posed from the player's
  own `Combat` through the same arm IK (`pose_armed`) that warriors use,
  with the weapon placed from the real eye (`Armed::eye`). So the swing you
  see in first person is the swing others see. First person hides the head,
  and the body's arm and sword replace the old floating forearm and sword
  (the bow still uses the viewmodel). Looking down, the body slides back
  under the camera (`PLAYER_LOOK_DOWN_LEAN`) so the chest doesn't fill the
  view. Crouching drops the hips with leg IK. There's no strike footwork
  for the player. **V** toggles an over-the-shoulder third-person camera
  (`--third` starts in it). Strikes are always wielded from the eye
  (`FirstPerson::eye`), not from the camera.
- **Sword:** idle, the blade points toward the dot, tilting 0→90° off
  straight ahead as the dot moves out to `HAND_MAX_RADIUS` (0.22 m). Hold LMB
  to grip:
  - The blade's angle locks in the hand and the hand's range grows to 0.55 m.
  - You swing it by moving the mouse. The blade stays rigid in the hand as the
    forearm turns (parallel transport).
  - Anything the hand or blade (1.0 m) passes close to is hit, once per grip.
  - **Speed is strength:** a slash's force comes from how fast the blade's tip
    is moving (relative to the eye, smoothed over 0.05 s; `Combat::pace`).
    Below 1.2 m/s it does nothing; it reaches full strength at 3 m/s (a brisk
    swing), and swinging faster adds nothing. Hits and grooves (depth, and
    half the width) scale with it, so a slow-motion slash cuts less, and a
    crawl cuts nothing.
  - **One slash per grip:** once a slash has hit or cut something and slows
    to nothing (stopping, or turning back, which takes the tip's velocity
    through zero), or its aim has swept 180°, it's spent (`Combat::spent`).
    Release and grip again to slash again. Holding LMB and waving the
    mouse is no longer a stream of cuts.
  - Release eases it back to idle (0.18 s).
  - **Technique crit (×1.5):** a full-length swing (the hand reached ≥ 0.16 m
    within 0.4 s) that connects as the hand crosses the inner circle. The
    ring turns green when it's set up. Any hit also has a 10% crit (×2).
- The sword only slashes: thrusting is the spear's job.
- **Spear:** hold LMB and drag the dot out to pull the spear back.
  - Release outside the center dot: a 0.14 s thrust (the dot snaps back to
    center), a short hold at full extension, then recovery.
  - Release inside the center dot: cancelled.
  - Holding through recovery charges again.
  - Hits need the shaft within 0.22 m of the target. A pull of 80% or more is
    a technique (×3); a hit near full extension is a crit (×2).
- **Bow:** hold LMB and drag the dot out to pull the string back (full draw at
  0.40 m). The string's tension (`BOW_TENSION`) keeps tugging the dot back
  toward center, so a full draw takes a quick flick and a release near its
  peak. Moving the hand when you release throws the arrow off along that
  motion (`BOW_WOBBLE`). Since the camera also slows to 35% while drawing, a
  powerful shot means flicking and settling the aim at once. Arrows fly
  8–24 m/s by draw (minimum 20%), fall under gravity, and stick in terrain.
  Holding through the 0.4 s cooldown draws again.
- **Terrain:** a gripped blade that meets terrain carves a sword mark along
  its motion and bounces back (the hand is knocked against its motion for
  0.3 s and input is ignored). A spear punctures terrain.
- **Hits:** each `Hittable` struck gets a `CombatHit` with damage, crit and
  technique flags. Knockback (`push_dir`) pushes away from the attacker plus
  the sideways part of the weapon's motion.
- **Armed humans** (`armed.rs`): villagers carry a sword or spear and use
  the same weapon system as the player. Each has its own `Combat`, advanced by
  the same `Combat::step` from its head's eye frame (`human::EYE`, facing its
  heading, tilted by an aim pitch). A small brain produces the same
  `WieldInput` a player gives (mouse motion + LMB). For example, a sword
  attack moves the dot to one side, holds LMB and sweeps it across. So hits,
  technique crits and terrain strikes are identical. They go after the
  nearest `Foe` (slimes, training dummies) within 9 m, close to about 1 m,
  face it and attack.
  - The body is posed from the shared `weapon_pose()`. The held weapon sits
    exactly where first person puts it (view space → the eye frame), the torso
    twists toward the hand and leans a quarter of the aim pitch, the head
    tilts the rest of the way up or down, and the right arm reaches it with
    two-bone IK
    (elbow down and out). The hand rests at chest height (`HAND_BASE`), so the
    arm is bent and relaxed from outside while first person shows the hand at
    the screen's lower right.
  - **Strike library:** attacks are pre-designed `StrikeDef`s, each a list of
    `Key`s for the dot (where to move it, whether LMB is held, how long to
    move, how long to hold), played back as mouse motion. They live in the eye
    frame, so a strike tilts with the aim: a level slash becomes a rising or
    falling one looking up or down.
    - `HORIZONTAL_SLASH`: draw the hand left (blade out to the left), grip,
      sweep the hand across to the right (the blade, rigid in the grip,
      sweeps level through the front), release. Tests check
      the blade stays within about 17° of level and goes left → ahead →
      right.
    - `OVERHEAD_SLASH`: blade raised straight up, chopped down through the
      front.
    - Four 45° cuts: `DIAGONAL_TL_BR` and `DIAGONAL_TR_BL` (falling), and
      their rising reversals `DIAGONAL_BR_TL` and `DIAGONAL_BL_TR`.
    - **Flow:** strikes end where they release. With a follow-up planned
      (a foe in reach, or the drill), the hand holds there for a beat and
      then carries straight on into the next strike's ready position. That
      travel is timed by distance (`travel` keys, `TRAVEL_SPEED`: 80% of a
      slash's sweep speed), so the sword moves between cuts at a steady pace
      a little slower than the cuts. It then holds at the starting point
      (`WIND_PAUSE`, 0.1 s on top of the settle, about 0.18 s visibly still)
      before firing, so each swing is easy to read. It only returns to guard when nothing
      follows. A test checks the hand
      never passes back through guard between chained strikes.
    - **Elbow:** as the dot moves away from center the hand also comes in
      toward the body (`hand_pull`, up to `HAND_PULL` 12 cm at a strike's
      starting radius), with the model elbow moving in with it so the blade
      turns exactly as before. The body's elbow is bent (about 105-115°)
      through every wind-up and extends to straight through the cut, like
      a thrust's draw-and-drive. Before this, a raised or wound-up hand sat
      out of reach and the arm stayed locked straight. A test checks every
      strike starts bent (< 135°), extends (> 160°) and never folds past
      45°. `human::solve_arm` is the arm solver, shared by the pose system
      and the test.
    - Every slash is the same shape (`slash!` macro: ready side → grip →
      sweep to the far side → release). A test checks each blade starts
      fully toward its ready side, passes straight ahead and ends about 36°
      past on the far side, staying in the plane of its line.
    - The arm model's elbow sits straight behind the resting hand
      (`arm_positions`), so the gripped blade turns cleanly about the axis
      across the hand's motion. An elbow off to the side rolled the blade and
      bent vertical and diagonal cuts sideways. This applies to the player's
      swings too.
    - `SPEAR_THRUST`: drag down and back while holding LMB, release.
    - `FIST_STRIKES` (keys also carry RMB, for the right fist): charge a
      fist with the dot where the punch wants it, then let go. Left and
      right jabs (dot centered), hooks (dot dragged across the body),
      backhands (dot on the fist's side), an uppercut (a right hook with
      the dot pulled up), and a one-two (quick left jab, charged right
      hook). Each steps the way its punch goes. Fist fighters close in
      tighter (`FIST_STANDOFF` 0.7 m, attack within `FIST_ENGAGE` 1.1 m).
      A test plays each one at a foe at that standoff and checks it throws
      the punch it means to and lands it.
  - **Guard:** at rest the dot sits up and a little left (`REST_HAND`), so
    the blade stands upright, tilted left (centered for spears and fists).
  - Demo: villagers carry swords or spears or fight bare-handed (every
    third). `--spar` has one drill every
    strike in the library on a training dummy, cycling the aim forward, up
    and down (`--weapon spear` / `--weapon fists`, `--around R` turns the pair to
    change the viewing angle, `--strike NAME` starts the drill at a strike,
    e.g. `--strike overhead`).
- **Reactions:** slimes squash, get knocked back and lose HP (3 × size). At
  zero they burst, splitting into two smaller slimes if they're big enough.
  Villagers get knocked back and flee for 4 s.

Demo: `spawn_creatures` places 5 villagers and 3 slimes. `--lineup` places
three still villagers facing the camera plus a slime, for screenshots.

## License

MIT (see [LICENSE](LICENSE)).
