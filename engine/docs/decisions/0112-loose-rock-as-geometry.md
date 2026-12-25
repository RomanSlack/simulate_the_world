# ADR 0112: Loose rock is instanced fracture-plane geometry, supplied by hashed rockfall walks

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `terrain-micro` (owner), `terrain` (its colour, normal and depth targets), `geology` (rock material, rock field), `apps/stw`

## Context

A height field has one surface per point. It cannot make a block with a gap under it, so loose rock drawn as relief looks fused to the ground and pinched at its base (`docs/research/olympus-joints.md`, shelf placement). Loose rock also has to be in the right places: below cliffs, in gullies and on ledges, with the big blocks at the toe. Scattering by slope alone gives neither cones nor sorting.

## Decision

1. **Shape.** 80 archetypes made in code at start-up: convex solids cut by three joint sets, random breaks and spalled edges (56 angular, 24 rounded for granite). Four mesh levels, 2400 to 44 triangles.
2. **Where.** Every steep rock cell of a planet-fixed lattice (about 5 m) releases hashed walks that run downhill, lose energy to friction, and stop. The tangent of the friction angle is 0.58 to 0.81 for small stones and 0.42 to 0.67 for blocks, so blocks run further: cones, filled gullies, stones on ledges and big blocks at the toe follow from one rule. The stopped walks give two cover fields, small and big.
3. **Which.** 9 size classes, octaves of the b axis from 1.8 cm to 9 m, each on its own integer lattice. Existence, size and shape come from integer hashes of the cell address and the cover fields.
4. **Resting.** A block of 0.3 m or more takes the plane through its ground samples, smaller ones the ground normal; each is buried by a hashed share, perches on a larger block, leans on a neighbour of its class, or is dropped if it has no room.
5. **Drawing.** Tiles are built on the CPU when they come within range of being 2.5 px, uploaded once in pages of up to 64 blocks, culled per page and drawn into terrain's targets before the depth copy. A 2048 by 2048 sun depth map holds the blocks' own shadows.
6. **Material.** Alpha 2/3 in `terrain.normal` marks a stone (hook of ADR 0093): `geology.rock` shades it with the cliff's rock.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Blocks as height relief in the terrain pages | No gaps, no overhang, no separate shadow; the state this replaces |
| The ray-marched grains of `terrain-micro` (`--micro`) | One recipe with one density everywhere, over its GPU budget; still the better path below 2 cm |
| Rigid-body settling | The pose would depend on the order of simulation, which breaks tile independence; not yet, could bake piles per archetype |
| Placement by slope and distance to rock | No cones, gullies or sorting |

## Consequences

- Loose rock is separate geometry with real gaps and shadows, and terrain, plants and water see it through depth.
- The CPU walks cost time when flying into new steep ground; tiles stream in at a fixed number per frame.
- Below 2.5 px (1.3 px from 0.6 m up) a block is gone. Out to 2 km the ground there gets the broken faces of stones a few pixels across (`terrain_micro.scree_color`, `scree_normal`), written into terrain's own shade and normal so its measured colour stays the mean. `terrain.depth` gained TEXTURE_BINDING for it. Beyond 2 km `geology` and `slopes` own the look.
- Plants do not know the blocks yet: a shrub or a grass tuft can stand through one.

## How we would know we were wrong

- Blocks visibly float or sink where the drawn terrain level differs from the one they were settled on.
- The pass costs more than its slice (layer README) at the talus pose on the reference machine.
- A blind reviewer prefers the ground without blocks at 1 m, 50 m or 1 km.
