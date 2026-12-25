# ADR 0303: The winter cold-air pool as a layer with a flat top, integrated in closed form

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** weather (extends ADR 0110), read by winter and the season scenes

## Context

ADR 0110 held winter haze under a lid fixed at 330 m over the valley floor, on most days of every winter spell. Ten winters of soundings at Salt Lake City say otherwise ([table](../research/air/air-inversion.md)): a pool exists 31 % of the time, its top is anywhere from 260 to 700 m (quartiles), sinks as the pool ages, and holds low cloud or fog in a quarter of its hours. There is no city here, so there is no smoke.

The march takes 48 steps over up to 100 km. A top a few tens of metres thick falls between two samples: point samples of a shallow layer seen from above scatter by more than half of its optical depth as the sample moves inside its step.

## Decision

1. `pool::at(day, hour, winter)` returns the height of the top, the haze extinction, and the extinction and base of a cloud that hangs from the top. It is a pure function of the date. Fronts pass every nine days or so at hashed days, each with at most one pool of hashed length. Measured storms and two measured pools (January and February 2013) take precedence over the hash.
2. The top is one altitude over the whole basin, taken from the lowest valley floor of the surveyed map. Ground above it is out of the pool, so ridges are its shores without any mask.
3. Each march step takes the exact integral of the layer over the altitudes it crosses (`pool.slang`, CPU twin in `pool.rs`). Edges can be as sharp as we like and the number of steps no longer matters for them.
4. The top has a slow swell (up to a few tens of metres, three wavelengths, estimated), looked up once per ray where the ray meets the top. Fog takes its light one free path behind that place and reflects like deep cloud over snow (0.75, a two-stream estimate).
5. With no pool, all of it is zero and the pass does not run.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More march steps, or steps bunched at the top | Costs time in every view and still leaves noise |
| Height fog in the atmosphere tables | Their columns are 125 m and more apart in height and know no basin |
| A simulated cold pool | Needs history, so a jump of the clock would need a spin-up. Later, if drainage flows must be seen |
| Fog as a cloud layer | ADR 0110: cloud columns come from a 28 km grid |

## Consequences

Any winter date has its own pool. The scene of 23 January 2013 has the measured one. Other layers can ask `pool::at` where frost and cold belong: below the top it is several degrees colder than above.

An eye under the low cloud sees ground lit by spread light only: `LocalAir::roof` gives the cloud over the eye and the engine moves the beam into the sky light for the whole view. That is right as long as the cloud hides whatever stands above it.

Not done: the pool is the same on both sides of the Oquirrhs and in every side basin lower than the top. The second, shallow dawn inversion is missing. The pool ends 50 km from the camera with the survey map.

## How we would know we were wrong

Bands or crawling noise along the top, a visible jump when the top passes the camera, haze in a scene known to be clear, or a clear-day picture that changes.
