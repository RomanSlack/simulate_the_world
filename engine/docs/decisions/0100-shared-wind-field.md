# ADR 0100: One planet-fixed gust field, read by every plant, with motion vectors

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** wind, plant-motion, apps/stw, render-core (`render.taau`), grass, shrubs, trees-broadleaf, trees-conifer. Supersedes the gust parts of ADR 0074 and ADR 0076 (the mean wind and terrain shelter of 0074 and 0075 stay).

## Context

ADR 0074 gave plants one mean wind times a pulse shared by the whole world (9.5 s period), and ADR 0076 added three sines along ECEF axes. Everything leaned together, trees moved as rigid bending poles, the pattern repeated every 10 to 20 m, and its phase counted from the first frame of the run, so the same world second looked different in two runs. TAA knew only the camera's motion, so moving blades smeared.

## Decision

1. `wind_velocity(rows, point, frame, lag)` in `layers/wind/shaders/wind.slang` is the only source of gusts. Three octaves of gradient noise (cells 74, 27 and 9 m) from integer hashes travel downwind at 1.0, 0.85 and 0.7 of the mean wind. The lattice is fixed to a map of the planet and carried by the wind's integral since the clock's zero, reduced in f64 on the CPU. A lag filters the octaves for slow plants.
2. The mean is scaled by terrain exposure on 150 m cells (over 1 on ridges, under 1 in hollows) for every plant. ADR 0075's shelter stays for grass and shrubs.
3. `layers/plant-motion/shaders/sway.slang` turns wind into offsets: stem bend and sway at the stem's own frequency, branches faster, leaves at 3 to 5 Hz. Layers add the offset and nothing else.
4. Passes that draw moving geometry write `vis.motion` (Rg16Float, NDC offset to the last frame from the object's own motion). `render.taau` adds it to the camera's. `app.terrain_bridge` clears it. A pass that draws something nearer than `vis.depth` says (the mapped trees of `trees_conifer.stand`) writes the difference between that thing's camera motion and the depth's.
5. The default breeze becomes (3.2, -2.6) m/s, an afternoon valley wind from the lake. Headless stills keep the clock paused, so the wind in them is the same in every run.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A simulated wind texture | State to initialise and stream; not a pure function of the clock |
| A camera-centred gust texture evaluated once | Cheaper per vertex, but a new binding in four passes other lanes own. Next step if the vertex cost shows |
| Springs per plant | History per instance, lost at every change of detail |
| Motion rebuilt in TAA from depth | A pixel does not know its height on the plant |

## Consequences

Any layer can move with the wind by including one file and one uniform of 28 rows. The map is one per degree of latitude; each plant reads its own, and gusts fade to the mean within 60 m of a parallel. Two evaluations per vertex (this frame and the last). Shrub crowns are ray-traced in a compute pass and do not write `vis.motion` yet. Airborne snow and rain still pulse with ADR 0074's harmonics and share only the mean wind.

## How we would know we were wrong

Two runs at the same second differ more than they do without this field (they already differ in the grass by about 4% of pixels), supersampled references show more shimmer with `vis.motion` than without it, or the vertex cost breaks a pass budget.
