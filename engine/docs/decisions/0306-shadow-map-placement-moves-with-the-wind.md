# ADR 0306: The placement of the cloud shadow map moves with the wind

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** clouds (publishes the placement), apps/stw and every reader of `clouds.sun_transmittance` (lighting-gi, the air of ADR 0305 and ADR 0132). Extends ADR 0037, decision 2.

## Context

`clouds.shadow` marches one map over 64 frames (256 with the Sun under 20 degrees) and dissolves it over as many. The map on the ground is then always two builds old, and it lay still where it was marched. In a 12 m/s wind at 24 frames/s that is 60 m behind the clouds, and 250 m at low sun (worked out). The dissolve also matched the old and new map at the camera's height, not the clouds'.

## Decision

1. `SunMapping` carries `time_s`, the cloud time it was marched for.
2. Readers take the placement from `CloudState::sun_map_at(camera, column, time)`, once a frame, never from `sun_map`. It moves the map by the clouds' wind times its age.
3. That wind, and the height the dissolve matches at, are means over the cloud layers above the camera, weighted by cover times optical depth.
4. Texture, resolution, build length and shader stay as they are. No GPU work is added.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Build faster | Costs GPU time every frame; this costs none. |
| One map per cloud layer, each with its own wind | Right for cirrus over cumulus too, but three textures and three lookups. Cirrus shadows are faint and soft. |
| Weight by opacity | Cirrus in twice the wind then pulls the cumulus shadows along: 17 m/s instead of 11 at 21 UTC on 2012-06-25. |

## Consequences

- Shadows of the layer that sets the wind lie where the current cloud, Sun and receiver height put them. Another layer's shadow drifts wrongly between two builds and the dissolve corrects it.
- Longer builds become affordable, for a finer map at the same cost per frame.

## How we would know we were wrong

- `clouds_bench shadow --fps 24 --utc-hour 25.7`: the error with the moved placement is not below that of the map left where it was marched (now p95 0.351 against 0.561).
- Shadows are seen to slide and spring back at each publish: the wind is wrong for the clouds in view.
