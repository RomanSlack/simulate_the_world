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
4. **Same placement as the far pass.** The steppe crowns of the layer's lattice (`Site`, `Crown`) are these plants. Empty cells may hold young plants, or shrubs of the openings in the oak belt. Open ground without a sagebrush community takes the shrub share of `landcover::shares`, which the materials' standing steppe (ADR 0103) is made from. From 240 to 300 m the plants thin out by hash and `Materials::sage_near` brings in the standing steppe's sagebrush. Cover and size agree there on average; single plants do not coincide (two lattices). In snow these plants are off and the standing steppe draws all of it.
5. **Species** follow height above sea level, hollows and aspect, in drifts of 8 to 30 m.
6. **Seasons.** Leaf fall, bloom and fruit are shares per element type and day of the year. The wood never changes.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better scattering rules on the ellipsoid shells of `shrubs.near` | No stem reaches a leaf, so close views stay wrong |
| Meshes through trees-broadleaf's archetypes | Its leaf cards start at 5 cm; sagebrush needs 20,000 leaves of 2 cm, and its levels would need a second leaf path |
| Unique geometry per plant on the GPU | Not yet: needs growth in a compute pass. Worth it if repeats show |

## Consequences

- Memory: 51.9 MB for leaves and wood (1.45 million leaves, 113,000 pieces of wood; logged at start), 0.2 MB for the density atlas, and an index buffer of 24 bytes per leaf of the largest plant. Growing takes 3 to 4.5 s at start on the shared pod.
- 19 individuals repeat. Yaw, two scales and tint hide it at 16% cover; a stand of one species may show it.
- Cost: at the owner view (67,000 plants placed) the `shrubs_steppe` group's fastest frames take 1.25 ms on an RTX 4090 shared with other renders (camera and sun map together). Not measured on the reference GPU.

## How we would know we were wrong

A visible pop when walking toward one plant, a crown whose mean colour changes by more than 5% between 5 m and 200 m, the same individual recognised twice in one view, or a `shrubs_steppe` timing group above the layer's ADR 0017 slice on the reference GPU.
