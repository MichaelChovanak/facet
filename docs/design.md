# Dungeon Core: design

You are a dungeon Core: a crystal heart that grows a living fortress. Heroes
come to steal you, beasts come to eat you. Most of the game is played as the
Core's **Avatar**, a monster that fights, gathers and carries the Core; between
fights the Core itself watches over its **Domain** from above.

Genre: tower defence × roguelike × vampire-survivors ramp, in facet's
destructible marching-cubes world. Endless, with a first arc of **10 nights**
ending in a boss raid on night 10.

Inspired by the living-dungeon research in the cultivation repo (Absorb /
Place / Command, Imprints, Domain, Influence); this is a lighter, action-first
take on it.

## Words

| Term | Meaning |
|---|---|
| **Core** | The crystal heart. Has Health; losing it all ends the run. An item: carried in the Avatar's inventory, or **seated** in the world. |
| **Seated** | Placed and rooted: it grows a Domain. Unseating it pulls the roots up. |
| **Domain** | The region a seated Core controls (a radius around it, growing as the Core levels). |
| **Avatar** | The monster you play. Carries the Core, fights, gathers, builds. Has its own small domain, its **Aura**. |
| **Aura** | The Avatar's small domain radius: lets it absorb kills and resources on campaigns away from home. |
| **Overseer view** | The Core's point of view: a free-flying camera bounded by the Domain (creative-mode style). |
| **Absorb** | Kills (and resources) inside the Domain or Aura flow into the Core as **Essence**. |
| **Essence** | Per-species energy from absorbing that kind of creature. What spawning that kind costs. |
| **Imprint** | Unlocked after absorbing enough of a species: the Core can now spawn it. |
| **Mob** | A creature the Core spawned. Defends the Domain. |
| **Raid** | A night's attack: heroes (to steal the Core) and beasts (to break it). |

## Rules (decided)

- **Carry or seat.** Carried, the Core is with you and can be moved anywhere,
  but **drains Health steadily outside a Domain**, can't spawn mobs and grows
  no Domain. Seated, it grows a Domain: absorbs what dies there, spawns mobs,
  and stops draining. Seating is "laying roots": the trade-off is safety and
  power versus mobility.
- **The Aura** is the Avatar's small domain: carrying the Core inside it
  still drains (the Aura is not a home), but kills and resources inside it are
  absorbed, so campaigns away from the fortress earn new Imprints and Essence.
- **Theft.** Heroes try to reach the Core, pick it up and carry it off the
  map. A stolen Core drains as it would carried. Kill the carrier to recover
  it. If it drains to nothing (or leaves the map), the run is over.
- **Breaking.** Beasts attack the Core's Health directly and break through
  walls to reach it. Wall toughness is material density (thatch < wood <
  earth < brick < stone).
- **Mob cost.** Spawning a mob costs its species' Essence, earned by killing
  that species inside the Domain/Aura. Absorbing enough unlocks it (Imprint).
- **Respawns are automatic** (quality of life). Recommended cost: a mob that
  dies returns most of its Essence (say 75%) to the Core and auto-respawns at
  the Core when the cost is covered, after a short delay. Losing mobs is
  attrition, not a chore; a mob that dies far from home still costs you.
- **Nights.** Days are for gathering, building and campaigns; each night
  brings a raid that ramps up. Night 10: a boss raid. Endless after that.

## Still open

- What the Avatar is (body, moves). The current human body and weapons stand
  in for now.
- What the Overseer can do besides watch: place blocks, spawn and command mobs,
  mark targets? (The research's Place / Command verbs fit here.)
- Core levelling: what grows it (Essence total? kills?), what a level gives
  (Domain radius, a boon draft vampire-survivors style).
- Day/night length, raid composition per night, the night-10 boss.
- Where heroes come from and where they flee to (map edge, camps).

## First playable slice (built, 2026-10-14)

1. **The Core item.** Start with it in the inventory. Seat it (place like a
   block); pick it up again. Core Health; drain while carried outside a Domain.
   HUD shows Core Health and whether you're home.
2. **Domain.** A seated Core's radius, drawn on the ground. Kills inside it
   are absorbed: Essence per species, an Imprint after N of a kind.
3. **Mobs.** With the slime Imprint, spawn slimes from the Core for Essence;
   they guard the Domain and auto-respawn.
4. **One raid.** Heroes (armed humans) walk in, cut through walls, grab the
   Core and run for the map edge; kill the carrier to drop it.
5. **Overseer view.** Toggle to a free camera inside the Domain and back.

Then (2026-10-14): **the horde** instead of discrete nights to start: wild slimes
keep coming, ever more, with special waves (swarm, giant, raid) every 75 s
(`waves.rs`).

Still to come: nights and the raid ramp, the Aura, levelling, the night-10 boss.
