# ADR 0110: March local weather over the generated terrain

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** weather, clouds (read only), apps/stw

## Context

The cloud march draws decks and one regional front. The snowfall pass draws drops within tens of metres plus a veil with one density for the whole view. Nothing in between existed: no fog pooled in the valley at dawn, no haze under an inversion, no mist in a wet canyon, and no rain shaft under an ordinary dark cloud.

## Decision

A `stw-weather` crate adds three passes after the cloud composite and before temporal AA.

1. `weather.map` evaluates the published cloud field for a 256 by 256 grid of vertical columns over 102 km: optical depth, cloud base, rain leaving the base, and the altitude above which terrain no longer shades that column from the sun.
2. `weather.air` marches 48 steps at half resolution through fog, haze, mist and rain, between the eye and the highest altitude that can hold any of them. Rain is sampled four times inside each step, because its threads are 30 to 200 m wide. Fog and mist are placed by a 512 by 512 survey of the generated terrain (height, basin floor, hollow floor), so they settle where this mountain holds cold air. Each step uses the shared atmosphere froxels, the terrain shade line and the cloud above.
3. `weather.air_composite` lays the result over `color.hdr` with depth-matched upsampling.

`day::at` gives the strengths as a pure function of the world clock, longitude and an integer day hash. A storm day also sets the cloud amount and ground wetness. No history is stored, so jumping the clock is safe. The storm's cloud clock runs from 03:00 to 03:00 local time and the sky is clear at the wrap. A longer clock was tried and stretched the clouds into streaks through wind shear.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Fog and rain as layers of the cloud field | Its columns come from a 28 km grid. Fog needs the terrain at hundreds of metres |
| Fullscreen analytic height fog | Cannot pool, break into patches, or be shaded by a ridge |
| Froxel volume | 100 km of range leaves kilometre slices where the shafts are |

## Consequences

The passes need `--clouds`. Rain falls only where the cloud above can feed it, so shafts follow the clouds without extra state. Fog does not yet dim the sunlight that reaches the ground below it. The snow or rain choice uses monthly Salt Lake City means and a lapse rate, so it is only meant for mid latitudes. The pattern drifts along fixed Earth axes, level only near the Wasatch. Ground wetness is one value for the view, not a record of where each shaft passed.

## How we would know we were wrong

Shafts under clear sky, fog that climbs a ridge, a visible edge at 50 km, or a cost above 1 ms on the reference machine.
