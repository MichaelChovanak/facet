# Sun Gate Island

**Author the journey. Let the forest decide what survives beside it.**
A player should be able to describe how to reach a place to another player.
They should still have to look around to find a particular fruit tree or
recognize what grew in last week's clearing.

## What you can play

Run `cargo run --release -- --island --seed 7`. Take the trail from the
landing through the gate, then turn uphill toward the second sun disk.
Visit both on foot. Repeat on seed 51. Use **1** and **3** to see the
relief and **4** to return to the beach.

| Decision | Who makes it today |
| --- | --- |
| Landing, stone gate, court, trail grade and clearings | The [island layout](../crates/demo/src/jungle/island.rs) fixes their positions. Both ruins are carvable terrain. |
| Where to expect mountains and bays | The layout sets two spines, headlands and an inlet. Seeded noise shifts the shore and ridge contours. |
| What each species looks like | The [plant catalogue](../art/subjects/field-botany/plants.mjs) defines the individual forms. |
| Where those plants start | [Establishment](../crates/demo/src/jungle/island/flora.rs) scatters potential founders, then gives trees up to three local dispersal rounds. Elevation, slope, substrate, estimated moisture, shade and spacing filter the results. |
| What happens after arrival | The [stand](../crates/demo/src/jungle/growth.rs) tracks individual fields, daylight, water and reserves. Sleeping advances growth, decay and replacement. |

The initial pass uses other trees' distances to estimate shade and uphill
neighbors to estimate run-on. It places established adults directly and
leaves some seeds to germinate in play. It does not simulate every previous
day of their lives. Clearings constrain the initial placement. Players may
later cut across the trail or change the canopy above it.

## Blue spires

The island favors a different tree at most sites within 12 m of a Blue
spire. These openings can support a lower palm or a fruiting tree while
keeping the same number of established trees. A few spires can still
grow side by side.

In both jungle modes the [planting code](../crates/demo/src/jungle.rs)
chooses among six silhouettes, favoring shapes missing within 20 m.
The original catalogue form shares species 30 with [five other forms](../crates/demo/src/jungle/spires.mjs).
Each new form has four variations in height and leaf placement. All use
the same 25 cm sampler. These are mature forms selected at planting.
They keep their own density data through growth, cutting and a fall.

## A larger island

I would start with a **single authored island** and a separate seed for
the living forest. Keep the coastline, river mouths, skyline, passes,
settlements and travel times stable once the routes feel right. Give
each landmark an arrival direction, a silhouette visible from a distance,
and an area where tall trees would hide the landmark. Author a few
individual plants only when a location depends on one, such as a great
tree serving as a village meeting place.

1. **Build the watersheds first.** Reuse the [ecosystem library](../crates/ecosystem/src/lib.rs)
   for broad relief, erosion, drainage and soil. Bake these at regional
   resolution and check that rivers cross the intended fords and leave
   settlement sites above water.
2. **Paint seed sources.** Choose which authored species can start in each
   valley, exposed ridge or coastal grove. Give them dispersal distances,
   shade and water preferences. Simulate establishment cheaply before
   building individual geometry. A windward cliff might carry a narrow
   band of mist-fed plants above an otherwise dry slope. The sheltered
   drainage below could support broad crowns and thick litter.
3. **Keep history outside the render radius.** Give each plant a stable
   identity independent of load order. Save terrain edits, cuts, deadwood,
   seed sites and the last simulated dawn per region. Distant undisturbed
   stands can track groups by species and age. Preserve exact individual
   state for damaged plants and active regrowth. Advance unloaded regions
   in daily steps and exchange water and seeds across their boundaries.
4. **Expand one valley at a time.** The present island keeps its whole
   25 cm grid resident. In a larger world only nearby terrain and plants
   should need full fields and collision. Test a round trip across a
   region boundary after felling a tree, sleeping and returning. Check
   for duplicate plants, revived stumps, missing litter and jumps in soil
   water. Measure peak memory, frame times and time to dawn before
   increasing the active radius.

The next playtest I would build is a second route to the court. Offer
a longer shaded stream path with usable resources and a short exposed
ridge with a clear view of the destination. Ask players to find the court
before nightfall with the distance hint hidden. Their route choices and
where they get lost will tell us which parts of the landscape still need
an author's hand.
