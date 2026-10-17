---
subject: broadleaf-ages
status: requested
---

# Broadleaf tree: ages

**What it is:** The warm broadleaf (`../warm-broadleaf/`, already modeled and approved) shown at five ages, so the procedural growth model can be tuned against each stage. Trees are grown in code year by year from a seedling: a trunk keeps climbing and puts out branches as it goes, branches fork at random and thicken as they age, and the leaves sit at the branch tips.

**Size (targets, may be refined):**

| age | years | height | crown width | trunk diameter |
|---|---|---|---|---|
| sapling | ~5 | 2–3 m | 1.5–2 m | 0.5 m (the thinnest wood the engine can draw) |
| young | ~15 | 5–6 m | 3.5–4.5 m | 0.6 m |
| mature | ~40 | 9 m | 7 m | 0.8–0.9 m (= warm-broadleaf) |
| old | ~90 | 12–13 m | 10–11 m | 1.3–1.5 m |
| ancient | 250+ | 18–22 m | 18–22 m | 3–5 m |

**Must read as:**
- The same species at every age: the same palette, round bubbly leaf lobes and warm, friendly mood.
- **One primary trunk** running up into the crown, with side branches of varying sizes and ages coming off it (heavy old ones low, slim young ones near the top, the odd dead stub). The leaves form **one full, bushy crown** of merged round lobes; the branches show under and inside its lower half.
- Ages read by structure, not just scale: a young tree is a slim stem with 2–3 limbs and a small round crown. An old tree has a broad, gnarled trunk, wide-spreading heavy limbs and a broken, lumpy crown. An ancient tree has a massive buttressed trunk and near-horizontal branches thick enough to walk on (the future foundation for a tree village).

**Moves:** None (destructible terrain, not animated).

**Variation:** Lean, branch count and sizes, crown asymmetry.

**Matches:** `../warm-broadleaf/` (palette, facet scale, lobe style). The 1.8 m human silhouette is required on every sheet.

**References / notes:**
- Wanted: one `turnaround`-style **lineup sheet** with all five ages side by side, front view, a shared ground line and the scale figure (`broadleaf-ages_lineup_v01.png`). Also wanted: a `detail` sheet of the mature and old trees from below, showing how the branches come off the trunk into the crown (`broadleaf-ages_detail_v01.png`).
- The engine can't draw wood thinner than ~0.48 m across. Thinner twigs exist only as leaf lobes, so don't draw thin exposed twigs.
- In `notes.md`, give per-age dimensions, the number of big branches, the height of the first branch and the clear trunk below the crown.
