# How a strike should move a tree

## Current behavior

The combat game and the jungle experiment have separate interaction paths.

- [Combat](../crates/facet/src/combat.rs) already models distinct contact shapes. A charged jab places a spherical crater along the aim ray. A hook sweeps a curved groove. A sword uses swing speed, angle, contact normals and penetration to cut a series of tapered grooves. The weapon list includes fists, sword, spear and bow. An axe would be a new weapon.
- The terrain receives `Landing::Cut(Shape)`. [Sculpting](../crates/facet/src/query.rs) computes a signed-distance difference. A sample becomes the lesser of its old density and the material-adjusted brush distance, quantized to eight bits. A stationary, identical second brush does no additional damage. A second strike can still dig deeper when its ray encounters the newly exposed surface.
- The field records zero crossings and detached pieces. [Debris](../crates/facet/src/debris.rs) credits materials to the attacker and requests particle bursts with zero directed fling. Entity hits and punch puffs carry direction, but the terrain path loses the strike's momentum.
- [The jungle](../crates/demo/src/jungle.rs) uses a spherical carving tool and a quick felling action. Its [support check](../crates/demo/src/jungle/growth/balance.rs) measures the surviving cross-section and estimates the moment from the crown. The [fall solver](../crates/demo/src/jungle/growth/fall.rs) gives the severed plant an initial angular speed, models forces at branch joints and the ground, and returns resting material to the editable field. Ordinary combat does not yet drive this solver.

## Proposed contact model

Record **cutting work** and **directed impulse** independently. Preserve the contact point, surface normal, direction, attacker, weapon, strike ID and arrival time. A single swing has a finite impulse budget split across its delayed contacts. More ray samples or a higher frame rate must never multiply the force.

| Contact | Local change to the material | Motion |
|---|---|---|
| Sword edge | A narrow cut. Added strength mainly increases depth and distance along the stroke. | Little sideways momentum. Weight and the surviving hinge choose the fall. |
| Axe | A widening wedge that removes a chip and leaves a weakened side. | Moderate impulse along the swing, with leverage from the contact height. |
| Fist | Broad compression. Only material that crushes or fractures leaves a crater. | A powerful blow can overwhelm the roots before a voxel disappears. A high or off-center hit adds rotation. |

Evaluate the root connection even when there are no removed samples. While it holds, let it absorb impulse and bend the trunk. Once it fails, release the root constraint and apply the residual impulse once at the struck part. Its linear velocity change is impulse divided by mass. Its angular momentum change is the cross product of the offset from the center of mass and the impulse. A cleanly severed but balanced trunk may briefly stand. A sufficiently strong punch can translate the whole tree before it starts falling.

A first implementation can reuse the contact-point impulse calculation in the jungle solver. Move the plant response into a shared engine module before connecting it to regular combat. Reconcile ownership at detachment so an intact moving crown never pays inventory rewards twice. Reserve immediate rewards for material actually chipped away.

## Acceptance checks

1. Strike the same marked trunk with a jab, hook, sword and axe. Compare removed volume, root failure, travel, rotation and material yield.
2. Repeat a stationary brush and confirm the crater is unchanged. Repeat an impulse with zero carving and confirm the root still experiences a load.
3. Repeat an identical swing at different sampling rates. Total impulse and total yield should agree.
4. Compare 25 cm and 12.5 cm samples. Weight mass by cell volume and support by cross-sectional area. Resolve a cut thinner than a cell with a connectivity test along its plane.
5. Cut a tree whose crown touches another species. Only the selected tree should detach, and shade should update for the survivor.
