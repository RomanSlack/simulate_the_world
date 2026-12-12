# ADR 0029: Rock niches for conifers on cliffs (qz_niche)

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** geology (and materials' quartzite), trees-conifer (stand and near instances)
**Review:** forest1 (trees-conifer) agreed the shape on 2026-12-12; implementation follows trees-conifer-0020.

## Context

In the vv014 photo the conifers on the Olympus faces grow in the open cracks and on the ledges: dark crowns threaded along the fractures and bed treads of pale quartzite. In the engine the stand on rock (ADR 0025 rest class 1, cover A_c) places its crowns on a planet-fixed 4 m lattice independent of the rock's structure. The quartzite material (geology-0001, `layers/materials/shaders/include/quartzite.slang`) already knows where the cracks and ledges are, as pure functions of the planet-fixed position: open cracks on both joint sets (8 and 7 m apart, 0.6 to 2.4 m wide, hashed per crack and per 128 m block, present along half their length, only where the set's trace runs near the fall line) and bed treads every 1.5 m (inside 12 m packages; the dip is provisional).

The lead's review of gallery 1064 also traced the face's 50 to 100 m olive blotches to the rest of class 1 cells, drawn as a continuous canopy colour where the photo shows discrete dark crowns on pale rock. Crowns placed in the rock's niches are the structural part of that fix.

## Decision

geology publishes one function, in Slang (included by the stand shader, like `rock_unmix`) and as an f64 Rust twin (CPU near instances):

`qz_niche(p, n_geo) -> float` in [0, 1]

- the chance that a crown's root zone at p hits a niche: inside an open crack, or on a ledge tread near its back wall. The field is smoothed over about 1.5 to 2 m (a root zone), so one jittered candidate per 4 m cell samples it without spikes;
- footprint: the crown cell (4 m), never the pixel. Existence must not change with distance. Terms below that footprint return their mean;
- `qz_niche_mean(block)`: the mean of the field over each planet-fixed 128 m block (the block hash the cracks already use), published so placement keeps the count exact locally (rule 4);
- trees-conifer keeps a candidate if `u < p_cell * niche(centre) / mean_niche(block)`, with the ratio capped so the product is at most 1. On stand-on-rock cells p_cell is low, so the cap should not bind. geology reports where it can (cover above 1 / max(niche / mean)).

Discrete decisions within 1 km come from the CPU twin (the stand reads them back through its cell table), so f32/f64 differences cannot split existence there. Beyond 1 km the GPU decides alone.

## Alternatives considered

| Option | Why not |
|---|---|
| Crack centrelines as segments per cell | More data and a second representation of the same field; a probability field fits forest1's rejection test directly |
| A class-wide niche mean | Rule 4 holds at the albedo scale; a global mean lets local counts drift |
| forest1 re-derives cracks itself | Two copies of the joint geometry would drift apart; one published function keeps rock and trees agreeing |

## Consequences

- One more shared function between geology and trees-conifer, with a CPU twin and a test that the block means hold (sampled mean within 1% per block).
- Changes to the crack or ledge parameters move the trees too; the material and the niche share constants.
- The bed dip is still provisional, so ledge niches move when it is measured.

## How we would know we were wrong

- vv014: crowns on the faces do not line up with the drawn cracks, or the face's tree cover changes beyond its noise (the count must hold).
- The rejection ratio hits its cap on more than 1% of stand-on-rock candidates.
