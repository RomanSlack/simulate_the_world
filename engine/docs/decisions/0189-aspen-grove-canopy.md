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
   of eleven leaf masses (one ball where a mass is under a pixel) over a bare trunk. The trunk covers its own width of the pixel, so a
   grove's edge shows pale stems before a shaded interior. The other stems of a cell widen the
   crown by at most a quarter. That is not enough yet, see Results.
4. **Light:** the same sun ray as for the conifers. One crown passes 26% of the sun. The floor between stems is shaded by up to 72% where the map is full of aspens.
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

- Conifer-a-b2's grouped map path returns before groves are added. A merge has to add them there too.

## How we will know it worked

Blind reviews against ADR 0113's far form at one pose above and one in front of a grove, no loss at
vv014 and olympus-air, and tree draw, tree sun map and stand time together under 1 ms more than
without aspens.

## Results, 2026-12-25

| Check | Result |
|---|---|
| 700 m above (`above`) | look 4 lost (too bright, equal crowns), look 5 won |
| 250 m above, hill at 200 to 500 m, slopes to 4 km (`front`) | look 4 won, look 5 lost narrowly: far slopes better, near hill worse |
| `front`, 27 September | look 4 won: colour changes grove by grove. Near hill about even |
| olympus-air | look 4 won, no loss named |
| vv014 | 0.25% of pixels differ by more than 16 of 255. No blind review |
| Tree draw, `front` / `above` | 4.94 to 0.66 ms / 7.35 to 0.52 ms (p50, RTX PRO 4500, shared) |
| Tree sun map, `front` / `above` | 0.53 to 0.01 ms / 0.30 to 0.01 ms (the same) |
| Stand pass | not known: other lanes' load swings it between 5 and 45 ms. The 1 ms target is open |
| Crown cover, near stems against canopy | 0.362 against 0.278: **fails** `tests/groves.rs` (limit 0.06) |

Look 5 is the committed shader. It also varies each crown's width by 0.70 to 1.12, which the test
does not see and which lowers the cover by about another 16%.

Before this can be accepted:

1. **Cover.** Raise the 1.25 limit and the 0.6 share in `groves::cells`, leave dead stems out of the
   near side of the test (they carry no crown), and move the shader's width variation into `cells`.
2. **Handover.** Move `HAND_M` from 140 to 210 m out to about 400 to 550 m. The critics prefer the
   first lane's airy crowns on the near hill and this canopy behind it. It costs instances: time it.
3. **Colour.** At 140 to 210 m the near aspens are paler and greyer than the canopy.
4. **Rim.** Edges are cut too sharply: young stems of falling height, single conifers inside.
5. **Season.** Bare and half-bare groves in late September. The canopy thins only with the mean date.
6. **Cost** of the stand pass on a quiet card, and a picture of a grove beside class 1 rock and one
   with snow on the ground.
