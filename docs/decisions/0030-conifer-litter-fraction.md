# ADR 0030: Conifer litter fraction for materials and grass inside 1 km

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** trees-conifer (publishes), materials (reads), grass (reads)

## Context

Under a conifer crown the ground is needle litter: brown-grey, with little grass. Outside a crown it is the open slope. Near the eye today, the ground under the near conifers (trees-conifer-0020, ADR 0026) is the same yellow-green as the open slope, so the trees look pasted on.

Past the handover (800 to 1000 m) the stand shader owns the whole pixel, ground included. There it can tint the ground under its own crowns without anyone else's help. The lead approved that part on 2026-12-12: a chroma-only shift under drip lines, with luminance and the clump mean kept.

Inside 1 km the ground is drawn by materials (`materials.albedo`, an albedo ratio with mean 1 over any footprint) and grass (blades and the far floor, grass-0002). Neither knows where the conifers stand. trees-conifer already holds that information exactly. The near placement's applied crown cells (4 m planet-fixed cells, integer hashes) are uploaded every placement as a GPU hash table (`hand_cell_table`, 2^18 slots, ADR 0026's applied callback), and the CPU has the same list.

Measured litter colour: USGS splib07a has no Douglas-fir litter spectrum. Its Lodgepole-Pine LP-Needles-2 (ASD) spectrum has the shape of dry brown needles (B 0.061, G 0.113, R 0.213, band means 430 to 490, 510 to 580 and 600 to 680 nm). The sample description must be confirmed before this is cited as measured (Kokaly et al. 2017, doi 10.5066/F7RR1WDJ).

## Decision

1. trees-conifer publishes one function, `conifer_litter(p_ecef) -> float` in [0, 1]: the litter fraction at a planet-fixed point. It is the drip-line disk of each applied crown in the 27 neighbouring cells: 1 inside 0.8 crown radii, falling to 0 at 1.2 crown radii, with the maximum over crowns. It ships as a Slang include, which reads the table buffer through a bind group the stand exports, plus a Rust twin that reads the CPU list. It is valid only where the table is valid (`F.hand.w`, the same coverage rule as the stand); elsewhere it returns 0.
2. trees-conifer also publishes the litter albedo, an RGB triple (above, pending the sample check), and the area-mean litter fraction of the current placement per 64 m block. Materials needs that mean to keep its mean-1 rule (point 3).
3. materials blends its albedo ratio toward litter colour over litter albedo × litter fraction, chroma only. It divides by the block mean blend so the footprint mean is unchanged (rule 4). The coarse view keeps the same mean, so the 6 km view does not change.
4. grass multiplies its blade density by (1 − t × litter fraction), and its far-floor canopy fraction by the same factor. The thinning factor t is TBD. It will come from the graminoid cover under mature stands in Mauk and Henderson 1984 (USDA FS INT-GTR-170, appendix C, northern Utah habitat types), compared with adjacent open communities. Clary's overstory-understory review found no definable canopy-to-understory relation in mature subalpine fir and spruce stands, so t may turn out small.
5. Off by default behind `STW_CONIFER_LITTER=1` until the lead has reviewed the stills, then on with `--forest`.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| The stand draws litter over materials inside 1 km | Breaks layer ownership of the near ground, and the stand would have to know materials' normals and roughness. |
| Materials recomputes conifer positions itself | Duplicates the lattice and the CPU existence decision. It would drift from the drawn trees (the 74% mismatch measured in ADR 0026 before the table). |
| A screen-space mask from the trees pass (shadow-like) | View-dependent: litter would move with the camera, and it is wrong under crowns seen from above. |
| Litter baked into terrain albedo data | The 500 m albedo cannot resolve 4 m crowns, and it is measured data that must stay as measured. |

## Consequences

- materials and grass gain one read-only dependency on trees-conifer (one bind group, one include). Without `--forest` it binds a zero table, and the function returns 0.
- Cost: 27 table probes per ground pixel inside 1 km, about the stand's crown test. Must be measured under the exclusive lock (target under 0.1 ms at the close view).
- The table becomes a published contract. Its layout (slot hash, probing) is frozen once this is accepted.

## How we would know we were wrong

- The 6 km vv014 band mean moves beyond noise with litter on. Point 3's mean correction failed.
- Litter discs pop when the placement swaps. The table and the drawn trees disagree.
- Owner review finds the litter discs look like decals. Then soften the edge with a planet-fixed noise, or drop the hook.
