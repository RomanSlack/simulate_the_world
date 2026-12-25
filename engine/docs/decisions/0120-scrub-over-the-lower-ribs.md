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

In `geology.rock`, `rib_scrub(x)` is 1 below about 2,170 m and 0 above 2,380 m, with a ragged edge from planet-fixed integer-lattice noise. Where it is 1:

- Steepness decides first: whole rock from 50 deg, full scrub to 32 deg.
- On the gentler ground the mean rock share is multiplied by 0.40, and `bed_noise` picks what stays: clumps of 1 to 4 m, drawn out 4 times along the beds in the measured block frame (dip 52.7 deg toward 340.1). The noise only buries rock. It never bares soil the lidar mask calls soil.
- The rest class goes to "ground", so shrubs fill the space between the beds.

The app resolve uses the same height line (`scrub_line`, exact geodetic height) for colour: ground between rocks there is brush instead of duff, held near luminance 0.072 where a bush is only a few pixels, and class 0 rock is 0.81 of its p95 end member (`rock_unmix.slang` logs that unpinned p95 rock as 1.23 times the photo). Above the line neither changes.

Everywhere: rock is `den * a_rock` instead of `c * min(a_rock / rho, 8)`. The cap cut blue first over dark plants and drew lime rock.

`STW_RIB_SCRUB=0` turns the scrub and its colour off for before and after pictures.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Clear only the rest class bit | Tried: almost no change, the rock share stays high and the rest turns to scree |
| Lower the rock share in the baked cells | Changes the shared data on every pod, and the bands need finer detail than 38 m |
| Let shrubs grow on rock pixels | Better close up (roots in cracks), and still wanted above the line; it needs a shrub contract change |

## Consequences

The line is a height, fitted to one mountain and one photo. scout-coverpattern measured rock by aspect on Olympus from 1 m images and lidar: 3% of the map on north slopes, 8% west, 28% south, 38% on spurs facing south. So the next version should lower the line on dry south faces and raise it to the north. The shared fix is a vegetation map that knows scrub from bare rock.

## How we would know we were wrong

A photo of another Wasatch face with bare ribs well below 2,170 m, or the canyon walls of Big Cottonwood losing cliffs that are bare in photos.
