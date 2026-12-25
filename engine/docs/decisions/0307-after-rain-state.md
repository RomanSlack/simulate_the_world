# ADR 0307: One state after rain for air and ground

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** weather, atmosphere (input only), materials, apps/stw, plant layers later

## Context

Rain changed only the soil between plants, by one number per place that dried in 38 s or 1.6 h. Haze never changed, loose stone stayed dry, and no slope dried before another.

## Decision

`stw_weather::after_rain::at(showers, now, up)` is a pure function of the rains so far, the clock and the place. It gives:

- `aerosol`: a factor on the usual column. `apps/stw` scales the haze with it in steps of 1/64, so the sky tables rebuild rarely. On a dry day the parameters are the same bits as before.
- Water per surface (`leaf`, `rock`, `bark`, `soil`): rain up to a store, less drying. Drying since the last rain is four numbers, one ECEF vector for the sun and one for the shade, so a shader finds the water on any slope with one dot product. This is exact while the face does not turn from the sun, and within 3% on 26 degree slopes over an afternoon (tested).
- `damp_air`, `low_cloud`: how close the air still is to its state at rain's end.
- `wet_reflectance` and `darkness`: Lekner and Dorf 1988, fitted to 32 measured surfaces.

`stw_weather::day::showers` supplies the rains of `--weather storm`, and `--weather rained=H` puts one before a chosen hour.

## Alternatives considered

- A wetness that eases towards its target each frame: depends on the path, not on the clock.
- A water map per terrain cell: right for shade by terrain and trees, but costs memory and a pass. The next step if the slope rule shows.

## Consequences

- Water left by rains before the last one uses level ground when a third rain falls.
- The beam is that of a clear sky; cloud after rain, cast shadow and wind do not slow or speed drying.
- The live Rain preset keeps its own frame by frame wetness.
- Plants stay dry until their layers read the state (see the table in docs/research/air/air-wet.md).

## How we would know we were wrong

Wet rock in the July sun two hours after rain, south slopes darker than north slopes the morning after, or haze visibly clearer after 5 mm of rain than AERONET allows (about 0.8 of the day before).
