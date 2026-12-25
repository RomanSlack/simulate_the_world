# ADR 0171: Light bounced between slopes comes from probes on a terrain clipmap

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `lighting-gi`, `apps/stw`, `shrubs`, `trees-conifer`

## Context

Shaded slopes are lit by the sky and by the land they face. `tools/bounce_ref.py` (CPU, ray traced over 20 m lidar around Mount Olympus, uniform sky, Lambert ground, about 1,500 shaded slope points steeper than 25 degrees per case) says how much. All numbers are green, over the sky light on the same points:

| Case | Ground | Bounce over sky: mean | p10, p50, p90 | Red, blue (mean) | Before this ADR the resolve gave (share of sky + bounce) |
|---|---|---|---|---|---|
| Evening, sun 21 deg (vv014) | measured cover | 0.09 | 0.02, 0.08, 0.21 | 0.14, 0.04 | 0.97 |
| Evening, sun 21 deg | all rock | 0.18 | 0.04, 0.15, 0.41 | 0.30, 0.08 | 0.94 |
| Afternoon, sun 64 deg | measured cover | 0.27 | 0.19, 0.26, 0.39 | 0.41, 0.11 | 0.81 |
| Afternoon, sun 64 deg | all rock | 0.62 | 0.45, 0.60, 0.89 | 1.00, 0.32 | 0.64 |
| Winter noon, sun 27 deg | snow, dark forest and cliffs | 0.65 | 0.12, 0.52, 1.44 | 0.94, 0.40 | 0.69 |

Most of it comes from land 100 m to several km away, which a screen-space pass (ADR 0115, a few metres) cannot see. The estimate it replaces (lighting-gi-0010) lights occluded sky with the receiver's own colour and ignores land below the horizontal, so it is worst on steep walls and beside snow.

## Decision

1. **Probes.** `lighting-gi::bounce` keeps 7 grids of 192 x 192 probes on terrain's cube-sphere cells (19 m to 1.2 km near the ground, coarser from high up), 2 m over the ground, addressed by integer cell. Each probe marches 64 fixed directions over the height grids once and stores which cell each ray met.
2. **Light.** Sun (with cast shadow) and sky on every met cell, times the measured ground colour (with the snow field over it), followed for 8 bounces along the stored hits. A new sun direction needs no new rays.
3. **Storage.** Irradiance as `c0 + c1 . n` per colour, separately per unit of beam and per unit of open-sky light, so the frame's own sun, sky and cloud scale it. First order alone gives a valley floor a third too much, so `c0`, `c1` are corrected to be exact on the ground's own normal.
4. **Use.** `lighting.sun` writes `light.bounce` (rgb: bounce over open-sky irradiance at the pixel's normal; w: on). The resolve, `shrubs` and `trees-conifer` stands add it to the visible sky in place of the old estimate. The sun part is scaled by the cloud map's mean over rings of 300 m and 1.2 km.
5. **No double count with ADR 0115.** A ray starts 0.8 of a cell out (15 m at the finest level). `lighting.local` works inside a few metres.
6. The work runs on a worker thread. Headless runs wait for it, so stills do not depend on its speed.
7. New probes go to a second texture, one level (1.8 MB) a frame, and are swapped in when complete. The finest level changes only a quarter of a step late, so a camera at a border does not flip.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Probes marched on the GPU, a few per frame | Same result; needs height and ground colour pages in one GPU structure. Later, if clouds must shadow single slopes in the bounce |
| Several heights of probes | Trees and birds high over a valley would gain; the ground does not. Later |
| Colour per horizon sector in the horizon pages | Cannot hold land below the horizontal, which is most of what a wall sees |

## Consequences

- Colour comes from the land that is there: snow lights forest from the side, a sunlit wall warms the shaded one.
- 12 MB of GPU memory, about 70 MB of CPU memory for the stored hits.
- Not covered yet: near trees and grass (own ambient code), the snow added live by a storm, moving cloud shadow slope by slope, a fade between one clipmap and the next (only the first one fades in, over 60 frames).

- **Double light with ADR 0300 (hour-sum):** its lit plain in `slope_sky` and these probes hold the same light. Whoever merges second must let the plain fade out as the probes come in (`light_around` in `light_shares.slang`, swarm/port-light).
- **State on 2026-12-25:** off by default (`STW_LAND_BOUNCE=1`). No picture, frame time or blind verdict exists yet; do not accept this ADR or change the default before they do.

## How we would know we were wrong

`bounce::tests`: open flat ground must light only walls; a white spherical bowl must match its closed form `rho F (1 - F) / (1 - rho F)` and never exceed the open sky. If shaded slopes in photos of known exposure are darker than the engine's with probes on, the ground colours or `e_sun / e_sky` are wrong first.
