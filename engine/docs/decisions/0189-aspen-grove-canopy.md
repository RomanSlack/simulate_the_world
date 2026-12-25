# ADR 0189: An aspen grove past its near stems is one traced canopy

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-broadleaf, trees-conifer (stand and tree map), apps/stw (two lines)

## Context

ADR 0113 draws aspens as instanced trees out to 3 km. The lane's shared L40S runs put that at 6 to
12 ms in and above groves (`merge/BLOCKS-MAIN.md`). The far form went wrong three times: widened
stems became plates on stilts, thinned stems became loose dots, merged leaves became pale specks.
All three come from drawing a closed canopy as separate leafy trees.

## Decision

1. **One list of stems.** `trees-broadleaf/src/groves.rs` works out the stems of a level 16
   block from the planet's lattice, ecology's stand model and the clones of ADR 0113. Every form
   reads it.
2. **Near:** a stem is an instanced tree inside 140 m. Between 140 and 210 m each stem changes
   over at its own hashed distance.
3. **Far:** the tallest stem of each level 21 cell (about 4.4 m) goes into the conifers' tree map
   (ADR 0090). The stand shader already walks that map once per pixel. An aspen there is a cluster
   of eight leaf masses over a bare trunk. The trunk covers its own width of the pixel, so a
   grove's edge shows pale stems before a shaded interior. The other stems of a cell widen the
   crown by at most a quarter.
4. **Light:** the same sun ray as for the conifers. One crown passes 14% of the sun.
5. **Clone:** colour, leaf-out and autumn come from the same trait word and season function, at the
   stem. Stems within 9 m of open ground are lower (0.74), so a clone is tallest in its middle.
6. **Conifers:** one tree per cell. A conifer keeps its cell where it reaches 0.7 of the canopy.
7. Past the map (about 5 km, or 3.5 to 6 m per pixel) the statistical canopy of ADR 0113 stays.

`STW_GROVE=1` turns it on while it is judged.

## Data

| Quantity | Value | Source |
|---|---|---|
| Stems of 7 m and more | 619 per ha at cover 0.62 | Utah FIA plots, `ecology/tests/stand.rs` |
| All stems, Pando | about 47,000 on 42.6 ha, 1,100 per ha | DeWoody et al. 2008, as quoted in search results; paper not opened |
| Crown radius | 0.349 h^0.69 m | FVS Utah, 8,746 Wasatch trees, `docs/research/crown-allometry.md` |
| Crown ratio 10/50/90% | 20 / 35 / 60% | the same |
| Trunk diameter over height | 0.0144 | the same |
| Rim height 0.74 within 9 m, crown transmission, gaps | none | estimates |

## Alternatives considered

| Option | Why not |
|---|---|
| Cheaper instances at every distance | Cost still grows with the stems in view |
| A separate grove height field and pass | A second walk over the same ground, and no order against the conifers |
| Two aspens per cell | Twice the map (52 MB more) for stems that are mostly under the first |

## Consequences

- Trembling is only a fixed grain in the direct light so far. It does not change with time.
- The map looks 130 m along a ray from the ground, so tops seen against ground much farther behind,
  or against the sky, are missing past 210 m. The skyline lane's crest crowns address the sky.

## How we will know it worked

Blind reviews against ADR 0113's far form at one pose above and one in front of a grove, no loss at
vv014 and olympus-air, and tree draw, tree sun map and stand time together under 1 ms more than
without aspens. Results are in `layers/trees-broadleaf/experiments.jsonl`.
