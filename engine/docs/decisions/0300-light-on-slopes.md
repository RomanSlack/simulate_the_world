# ADR 0300: Ground takes the sky and the lit plain from SH9 at every hour, and its level value from an integral

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `atmosphere` (contract of `atmosphere.sky_sh9`), `apps/stw`

## Context

By day the resolve lit a slope with the level sky light times 0.6 + 0.4 n.up. That has no bright side of the sky and almost none of the light a sunlit plain throws up. Open faces of 70 degrees towards the sun's side got 0.39 of their sky and ground light at sun 10 and 0.52 at 70, a vertical face turned from the sun 0.57 at 70 (`layers/atmosphere/tests/hours.rs`, reflectance of the plain 0.15, a face's own shadow on the plain counted); 20 to 35 degree slopes turned from a low sun got up to 1.26, too much. `atmosphere.sky_sh9` already covers the whole sphere, sunlit ground included, but was used only below sun 3 degrees or with `STW_SLOPE_SKY=1`.

SH9 has a fault of its own: on level ground in twilight it gives 1.15, 1.16 and 1.07 times the integral of the same sky at sun -6, -9 and -12 degrees, because the light then sits in a narrow band at the horizon.

## Decision

1. `atmosphere.sky_sh9` has a tenth entry: the irradiance of the same sky on a level surface, W m^-2, summed over the same cells. The first nine do not change.
2. The app takes level sky light from that entry. The difference to SH9 on level ground is the band SH9 lacks: it is added to the lobe as the fourth band's zonal term, difference x P4(n.up).
3. The SH9 lobe lights terrain, rock, snow and litter at every sun height. Under clouds its share is the mean share of the beam they let through; the rest stays 0.6 + 0.4 n.up.
4. The lobe assumes a sunlit plain. It is replaced by what the face sees of it: a face turned from the sun looks first at its own shadow (closed form for a long face), and clouds and mountains shade the rest: `light.sky_vis`.y on faces turned to the sun, the mean of the clouds on the others.

## Consequences

- Cliffs, banks and steep shaded slopes get more light by day, and warmer light. Level ground does not change by day beyond the 3 to 8% by which SH9 was too high.
- `STW_SLOPE_SKY=0` gives the old curve, for comparison.
- Trees, shrubs, grass and the stand keep their own sky factors.
- The plain has one reflectance (the regional mean) and no relief. In a narrow canyon the opposite wall comes from `light.sky_vis`, not from here.

## Alternatives

- Add a ground term to 0.6 + 0.4 n.up: fixes faces turned from the sun, not the bright and dark side of the sky.
- More SH bands (l = 4): fixes twilight too, at 25 coefficients per consumer.

## How we would know we were wrong

`tests/hours.rs` holds beam and level sky to 12 summers of NOAA SOLRAD data in Salt Lake City, and open slopes to the integral within 20% from sun -6 to 70 degrees. A photo of a shaded cliff over a lit plain that is clearly darker than ours, at a known exposure, would speak against point 4.
