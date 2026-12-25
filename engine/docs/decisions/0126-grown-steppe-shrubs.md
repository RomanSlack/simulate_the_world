# ADR 0126: Steppe shrubs are grown plants from arm's length to 300 m

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `shrubs` (new pass `shrubs.steppe`), `materials` (start of the far steppe's sagebrush), `apps/stw` (wiring). Changes ADR 0095 point 6 for sagebrush and rabbitbrush.

## Context

Sagebrush, rabbitbrush, bitterbrush, snowberry and serviceberry cover the valley floor, the benches and the openings between oak mottes. A sagebrush is recognised by its structure: a few thick crooked trunks with shredding bark, leaves only at the ends of the shoots, dead grey twigs inside, last year's flower stalks above the crown. Leaves scattered on ellipsoid shells (ADR 0095) have none of that, and their crowns read as umbrellas on black sticks.

## Decision

1. **Grown individuals.** `src/grow.rs` grows a few plants per species (19 in all) from integer hashes when the engine starts: trunks, boughs, twigs, leaves on shoots, dead wood, bark strips, flower stalks. Every plant on the ground is one of them, turned, scaled and tinted by its lattice hash. No file is stored or read.
2. **One plant at every distance.** The leaves are in hash order. A level draws the first k of n at sqrt(n / k) times the size, and the k thickest pieces of wood. Leaf area, form and colour stay, from half a metre to 300 m.
3. **Light through its own leaves.** Each individual has a 20^3 leaf area density grid. Every leaf marches it toward the sun. Sky access is computed from the same grid when the plant is grown.
4. **Same placement as the far pass.** The steppe crowns of the layer's lattice (`Site`, `Crown`) are these plants. `shrubs.surface` draws the same crowns from 240 to 300 m on. Empty cells may hold young plants, or shrubs of the openings in the oak belt.
5. **Species** follow height above sea level, hollows and aspect, in drifts of 8 to 30 m.
6. **Seasons.** Leaf fall, bloom and fruit are shares per element type and day of the year. The wood never changes.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better scattering rules on the ellipsoid shells of `shrubs.near` | No stem reaches a leaf, so close views stay wrong |
| Meshes through trees-broadleaf's archetypes | Its leaf cards start at 5 cm; sagebrush needs 20,000 leaves of 2 cm, and its levels would need a second leaf path |
| Unique geometry per plant on the GPU | Not yet: needs growth in a compute pass. Worth it if repeats show |

## Consequences

- Memory: 39.5 MB for leaves and wood (1.1 million leaves, 90,000 pieces of wood; logged at start), 0.2 MB for the density atlas.
- 19 individuals repeat. Yaw, two scales and tint hide it at 16% cover; a stand of one species may show it.
- Cost grows with the screen area of the shrubs, not with their number: about one leaf per two pixels.

## How we would know we were wrong

A visible pop when walking toward one plant, a crown whose mean colour changes by more than 5% between 5 m and 200 m, the same individual recognised twice in one view, or a `shrubs_steppe` timing group above the layer's ADR 0017 slice on the reference GPU.
