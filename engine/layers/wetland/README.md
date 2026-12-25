# Layer: Wetland (`wetland`)

**Maturity:** M1 (first live version, on with `--rivers`; `STW_WETLAND=0` turns it off). Crate `stw-wetland`.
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

- Shadows of plants on the river surface and on each other are an analytic extinction, not cast shadows.
- Great Salt Lake shoreline, salt flats and saltgrass.
- Coyote willow thickets on the bars.
- Bank silhouettes above the plain (ADR 0114).

## Log
