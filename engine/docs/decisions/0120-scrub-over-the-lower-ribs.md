# ADR 0120: Scrub closes over the lower ribs, hard beds stay bare

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** geology (`geology.rock`), app resolve

## Context

At photo pose vv014 the lower ribs of Mount Olympus, below about 2,280 m, are closed Gambel oak and maple scrub. Rock shows there as thin bands along the bedding. The engine drew them as bare tan domes, because three things agree on "rock":

- The lidar cover map marks these cells as mostly bedrock (steep, no trees above 2 m). Scrub a metre or two high over ledges passes for bare ground.
- Cells of rest class 1 ("trees on rock") have no soil at all, and shrubs skip rock pixels.
- The 2.4 m masks print the lidar's shapes, not the beds.

Measured on the trial merge of all lanes, vv014, forest_mid box: mean luminance 0.216 against 0.076 in the photo.

## Decision

In `geology.rock`, `rib_scrub(x)` is 1 below about 2,170 m and 0 above 2,380 m, with a ragged edge from planet-fixed integer-lattice noise (about 60 m each way). Where it is 1:

- The mean rock share is multiplied by 0.38.
- The rock that stays is chosen by `bed_noise`, noise stretched 4 times along the beds in the measured block frame (dip 52.7 deg toward 340.1), so outcrops run as bands with the bedding.
- The rest class goes to "ground", so the slope cover (ADR 0104) and the shrubs fill the space between the beds.
- Steepness gives rock back: full scrub to 37 deg, and from 57 deg about 85% of the rock stays, with brush only in cracks.

In the app, the ground between rocks is held at or below luminance 0.072 next to rock: there the terrain texel is mostly pale rock, and brush drawn with it came out lime.

`STW_RIB_SCRUB=0` turns the cover part off for before and after pictures.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Clear only the rest class bit | Tried: almost no change, the rock share stays high and the rest turns to scree |
| Lower the rock share in the baked cells | Changes the shared data on every pod, and the bands need finer detail than 38 m |
| Let shrubs grow on rock pixels | Better close up (roots in cracks), and still wanted above the line; it needs a shrub contract change |

## Consequences

The line is a height, fitted to one mountain and one photo. North faces should have a lower line and dry south faces a higher one. The shared fix is a vegetation map that knows scrub from bare rock.

## How we would know we were wrong

A photo of another Wasatch face with bare ribs well below 2,170 m, or the canyon walls of Big Cottonwood losing cliffs that are bare in photos.
