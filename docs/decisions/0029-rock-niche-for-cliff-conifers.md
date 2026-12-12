# ADR 0029: Rock niches for conifers on cliffs (qz_niche)

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** geology (and materials' quartzite), trees-conifer (stand and near instances)
**Review:** forest1 (trees-conifer) agreed the shape on 2026-12-12; the lead asked for it after gallery 1102 (crowns on the face read as an even scatter).

## Context

In the vv014 photo the conifers on the Olympus faces grow in the open cracks and on the ledges: dark crowns threaded along the fractures and bed treads of pale quartzite. In the engine the stand on rock (ADR 0025 rest class 1, cover A_c) places its crowns on a planet-fixed 4 m lattice independent of the rock's structure. The quartzite material (geology-0001, `layers/materials/shaders/include/quartzite.slang`) already knows where the cracks and ledges are, as pure functions of the planet-fixed position: open cracks on both joint sets (8 and 7 m apart, 0.6 to 2.4 m wide, hashed per crack and per 128 m block, present along half their length, only where the set's trace runs near the fall line) and bed treads every 1.5 m (inside 12 m packages; the dip is provisional).

The lead's review of gallery 1064 also traced the face's 50 to 100 m olive blotches to the rest of class 1 cells, drawn as a continuous canopy colour where the photo shows discrete dark crowns on pale rock. Crowns placed in the rock's niches are the structural part of that fix.

## Decision

geology publishes one function, in Slang and as an f64 Rust twin (CPU near instances). Implemented on geology-0001 (2026-12-12):

- GPU: `layers/geology/shaders/rock_niche_frame.slang` (the `NicheFrame` uniform and `qz_niche_seed`), then the consumer defines `OctaveSeed3 qz_seed(uint slot) { return qz_niche_seed(F, slot); }`, then `#include "rock_niche.slang"` (which includes the quartzite material, so the cracks are the same code). `float3 qz_niche(NicheFrame f, float3 p_rel, float3 n)` returns (niche, mean, niche / mean) at a camera-relative point on a surface of normal n. `shaders/niche_check.slang` is a working example of the include order.
- CPU: `stw_geology::niche_frame(cam_ecef) -> NicheFrame` (upload once per frame) and `stw_geology::qz_niche(p_ecef, n) -> [niche, mean, ratio]`, `niche_mean(n)`, in f64.

The field:

- niche = b + (1 - b) x hit, where hit is the share of the nearest open crack's width inside a 3.5 m root zone (1 when the zone holds the crack), for each joint set weighted by how close its trace runs to the fall line and by the crack length mask (32 m cells; B takes the mask's complement), the larger of the two sets. These are the material's cracks: 8 m (A) and 7 m (B) apart, 0.6 to 2.4 m wide, hashed per crack and per planet-fixed 128 m block. Version 1 has cracks only; ledges follow the measured bed dip.
- The root zone is the footprint: existence never depends on distance or on the pixel.
- mean is the expectation of niche over positions on a surface of that orientation. It is local and exact in expectation, rather than a per-block average: the per-set hit means (0.994 x root / spacing for A, 1.010 for B) are measured by the test `niche_mean_holds` (200,000 points over 2 x 2 km per face: mean of niche / mean 1.0000 on an A face and on a B face). b is chosen so the mean is at least 0.4, so niche / mean is at most 2.5. With class 1 cell covers up to about 0.4, p x niche / mean stays at most 1 and the cap never binds.
- trees-conifer keeps a candidate if `u < p_cell x niche / mean`. On a face where one set runs down the fall line, the ratio runs from 0.58 (no crack in the root zone) to 2.5 (a crack held whole).
- Within 1 km the stand reads existence from the CPU twin, so f32/f64 differences cannot split existence there. GPU vs twin (test `niche_gpu_matches_twin`, 4,096 points, L40S): max |niche difference| 0.0003, mean 8e-6.

Every hashed crack and bed index in the material is taken modulo its cells per phase period (`qz_wrap`). The phases are reduced in f64 at the camera, so without the wrap a point's pattern jumped when the camera crossed a reduction boundary (found while writing the twin).

The lidar rock mask's non-rock sub-cells would be a stronger placement signal than the cracks, but only the GPU passes hold the field. A CPU reader of the margins plus a GPU function over the field buffers is a follow-up item of this ADR (option a); for now trees-conifer uses the cell's f plus the niche (option b, agreed with forest1).

## Alternatives considered

| Option | Why not |
|---|---|
| Crack centrelines as segments per cell | More data and a second representation of the same field; a probability field fits forest1's rejection test directly |
| A class-wide niche mean | Rule 4 holds at the albedo scale; a global mean lets local counts drift |
| forest1 re-derives cracks itself | Two copies of the joint geometry would drift apart; one published function keeps rock and trees agreeing |

## Consequences

- One more shared function between geology and trees-conifer, with a CPU twin, a test that the mean holds (niche_mean_holds) and a GPU-vs-twin test (niche_gpu_matches_twin).
- Changes to the crack or ledge parameters move the trees too; the material and the niche share constants.
- The bed dip is still provisional, so ledge niches move when it is measured.

## How we would know we were wrong

- vv014: crowns on the faces do not line up with the drawn cracks, or the face's tree cover changes beyond its noise (the count must hold).
- The rejection test's product p x niche / mean exceeds 1 on more than 1% of stand-on-rock candidates (cell covers above 0.4).
