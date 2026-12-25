# Layer: Wetland (`wetland`)

**Maturity:** M1 (first live version, on by default; `--no-rivers` turns off the rivers and it, `STW_WETLAND=0` only the wetland). Crate `stw-wetland`.
**Bands:** B2 to B5.
**Depends on:** `water-rivers` (course of the Jordan, `planform`), `terrain` (heights, `terrain.depth`), `atmosphere` (sun and sky), `lighting-gi` (`light.sun_vis`), `render-core`.
**Depended on by:** `water-rivers` (its scene copy shows banks and reeds), `apps/stw`.

## Purpose

The wet part of the valley floor as it would be without people: cut banks and point bars, mud margins, oxbows and backswamp pools, cattail and hardstem bulrush marsh with last year's dead stems, sedge meadow. It does not own the running water surface (`water-rivers`), lakes (`water-lakes`), trees and willows (`trees-broadleaf`) or the colour of dry land.

## How it works

| Part | What |
|---|---|
| `src/field.rs` | 4 m map in 256 m tiles around the river, built once at start |
| `src/plants.rs` | shoots by integer hash per 8 m tile, in rank order: farther tiles draw a prefix, and survivors widen |
| `wetland.geometry` | view-ray cut of banks and basins (at most 48 steps, only where a pixel is under 0.35 m), then plant blades by vertex pulling |
| `wetland.ground` | mud, banks, still water with screen-space mirror of the plants |
| `wetland.plants` | plants over the water, and the stand as a surface from 45 to 170 m on |

Reflectances: cattail, bulrush and sedge from the optics lane's measured table (`docs/research/measured-optics.md`); mud and silt from its valley soil rows.

Shoot density: 32 per m^2 in a closed cattail stand, before clone thinning. Heights: cattail about 2 m, hardstem bulrush 2.2 m, sedge 0.6 m. These are common ranges for the species, not local measurements (UNVERIFIED for the Jordan).

## Not yet

- The shade of reeds on water and on each other is an analytic extinction, not cast shadows (trees and shrubs cast theirs).
- Great Salt Lake shoreline, salt flats and saltgrass.
- Coyote willow by height above the water (scout-riparian, `docs/research/riparian-belts.md`): the stands follow distance only.
- Bank silhouettes above the plain (ADR 0114).

## Log

**2026-12-24, wetland-0001 (first version).** Views in `bench/wetland/poses.sh`; every attempt in `experiments.jsonl`.
- Kept: natural Jordan course (Kinoshita meanders, neck cut-offs, 200 or so oxbows), banks and bars cut in the view ray, marsh and sedge plants, pools with a screen-space mirror, the Great Salt Lake margin by height above the lake level, trees and grass out of the water.
- Blind reviews: the new version preferred at 500 m (twice) and at the marsh edge ("could be taken for a photo").
- Learned: the sun shadow maps hold the uncut plain, so everything below it is shaded. The passes take the light of the plain around the pixel instead, plus the bank's own shadow from the field.
- Learned: the river pass drops its water where the ground stands above its level by more than 0.3 m plus a footprint, so the bed must be lowered at every distance.
- Cost, RTX 4090 pod shared with other runs, all three passes, p50: 1.4 ms at `bank`, 1.2 ms at `bank2`, 1.8 ms at `marsh2`, 0.33 ms at `over` (500 m), 0.06 ms at vv014, 0.04 ms at the owner's stand. Not measured on the reference machine. The field and course take about 3 s at start on the pod.
- Open: oxbows are near black from 500 m, and it is the light and not the water colour (r16). The wall of a cut bank is too even (no slumps), basins follow the 32 m ground samples instead of being level, plants cast no shadow on banks or water, no willow thickets on the bars yet.

**2026-12-25, wetland-0002 (rivers on by default, second shift).** Review poses in `bench/wetland/set2.sh`; `tests/build_time.rs` prints new ones after a change of the course.
- Kept: the river leans on bluffs instead of cutting them; field built per block (same bits, 11.5 to 2.1 s on 8 threads) on a worker; cut banks in bites with slumps, clods, a turf mat and roots; cottonwood and willow stands by writing the riparian community into trees-broadleaf's field (`riparian.rs`); shadows of trees and shrubs from their sun maps; no pools on bluffs.
- Learned: the near black oxbows were the shade of reeds that were not drawn. `canopy()` compared the hit with the plain, while still water lies up to 2.5 m lower. Sky light, Fresnel and roughness were right.
- Learned: a frame of 10 ms in our passes is a slow card, not a slow pass: all other passes take the same factor longer in the same frame.
- Learned from blind reviews: big angular blocks read as an embankment, reeds over a whole loop hide it, 59 % dead bulrush (measured, FEIS) reads as October.
- Open: tufts of cattail stand on the slope behind pose `bank`, where the 32 m ground samples miss the hill; the stand's top is level like a hedge; no plant shadows beyond the trees' 512 m map; belts of cattail and hardstem by depth (`docs/research/species/cattail-bulrush.md`, B).

**2026-12-25, cost-wetland (the same picture for less).** `STW_WETLAND_FAST=0` gives the old work back, for comparison. RTX 4090, shared, p50 of 197 frames, all three passes: `marsh2` 1.60 to 1.14 ms, `bank` 1.29 to 0.77, from 500 m up (`over`) 0.33 to 0.28 ms. Largest part: `wetland.geometry`, 1.01 to 0.60 and 0.93 to 0.47. Not measured on the reference machine.
- The bank and lump noise is read only where a bank can be; the ray march ends when it has arrived, and is not refined where it never left the terrain; ground that keeps the terrain's colour gets no material, no gradient noise and no light; the distant stand is skipped before its noise where nothing grows; `wetland.plants` does not shade again what stands 1 m or more above the water.
- Blades are indexed strips: 176, 72 and 30 vertices per plant instead of 462, 162 and 60.
- Counted at `marsh2`: 40,250 plants placed, 8,174 in view (2,016 of them already thinned out by rank), none with a blade under a pixel; the blades cover about 2.8 million pixels in all (reckoned from length and width), 1.3 per pixel of the frame.
- Vertices are not the cost: drawing 1.35 million instead of 5.4 million (cull, STW_WETLAND_CULL of fast-cull-plants) saved about 0.05 ms. The cull is not in: in shared runs most marsh frames then showed 11 ms more in this pass. fast-cull-plants found the many draws at fault, not the plants left out: the same plants cut into about 33 draws read 5.8 to 6.7 ms instead of 2.2 (RTX 3090, shared). Whether a quiet card shows it is not known. Here it stays at one draw per level.
- These numbers are from before the wetland lane's second shift (5541247f). On top of it: lumps up to 1.75 m and steep faces are in the bounds, tree shadows are read lazily too, and wetland.plants shades every plant again, because the lakes now lay water by coverage from afar. This form was not compiled, tested, timed or seen: builds were closed.
