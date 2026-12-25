# Cloud shadows on valley and slopes

Lane air-cloudshadow, 2026-12-25. "Read": in the paper's own text. "Run": measured here. "Worked out": arithmetic on those.

## Light in the shadow and beside it

| Source | Scene | Shade / clear sky | Sunlit / clear sky | Shade / sunlit |
|---|---|---|---|---|
| He et al. 2024, table 2 (read) | shallow cumulus, 12% in shadow, Sun 53 to 55 deg up, broadband, traced in 3D and checked against pyranometers | | | 294 / 1076 W/m2 = 0.27 (0.26 to 0.31 over the other six cloud variants) |
| Mol et al. 2023a (read) | cumulus, base 1,750 m, sensor grid | 0.29 to 0.32 (worked out: the gaps less 0.80) | 1.09 to 1.12 | 0.27 to 0.29 |
| ACP 26, 5727 (2026) (read through a page summary, quotes only) | dense network, ARM SGP | | 1.13 to 1.20, about 0.02 more within 200 m of the shadow | |
| Engine (light and shade-truth, their runs) | 21:00 UTC, Sun 64 deg, green: beam 156, sky 28.6 W/m2 | 0.18 (worked out) | 1.05 (worked out) | 0.17 |
| Engine with the sky light shade-truth traced (43 W/m2) | same | 0.27 | 1.14 | 0.23 |

- Clear-sky light on level ground for the engine rows is 140 + 28.6 / 1.39 = 161 W/m2; 1.39 is the cloud sky ratio in the clouds README, for another run, so those two columns are estimates.
- Both columns ask for the same change: more light from the clouds. Lifting only the shade would leave the gaps too dull.
- Direct light is zero in full shade, in nature and in the engine. The shade's light is all sky light, so no floor belongs in `light.sun_vis`.
- The shade is bluer than clear light by about 30% (short over long band); light of the clear sky alone would be 75% bluer (Mol et al. 2023a, read).
- Diffuse light sometimes rises at a shadow's edge and sometimes stays the same across it (Mol et al. 2023a, read). One sky value for the whole view is a fair first order.

## Place, speed, edge

| Question | Should be | Before | Now |
|---|---|---|---|
| Crest at 3,000 m against valley at 1,300 m | shadow displaced by 1,700 m / tan(Sun's elevation) | exact: the map lies perpendicular to the Sun | exact, now tested (`shadows_follow_cloud_sun_height_and_wind`) |
| Speed | the wind at the clouds | right on average, by blending maps that were 2 builds old | the map's placement moves with that wind every frame |
| Distance behind the cloud, 12 m/s wind, 24 frames/s (worked out) | 0 | 60 m, with the Sun under 20 deg 250 m | 0 for the clouds that set the wind |
| Publishing a new map | nothing moves | old and new map matched at the camera's height | matched at the clouds' height and time: under 1 m (tested) |

Checked on the GPU (run, pod 5, RTX 3090, `clouds_bench shadow --fps`, clouds of 21 UTC, 1,500 ground points against the CPU march through the same clouds):

| Sun | Age of the map | Error of the transmittance, p95 / p99: map left where it was marched | carried by the wind |
|---|---|---|---|
| 64 deg, 60 frames/s | 1.2 s | 0.077 / 0.350 | 0.065 / 0.308 |
| 13 deg, 24 frames/s | 13 s | 0.561 / 0.826 | 0.351 / 0.621 |

With the finer footprint (below), on the merged code: 0.079 / 0.348 against 0.067 / 0.309 at 64 deg, 0.556 / 0.825 against 0.348 / 0.623 at 13 deg (map left still against map carried by the wind).

The rest at low sun is not explained. It does not shrink with the footprint, so it is not the softness of the map. One candidate: over the valley at 21 UTC the cumulus moves at 10 m/s and the cirrus at 23 m/s, and one placement can follow only one of them. It follows the optical depth, so the cumulus. To test: the same run without drift (`--fps 100000`), which shows the error a fresh map has.

## Width of the edges

A cloud 1 km above the ground blurs its shadow by 9.3 m (the Sun's disc, 0.53 deg). Mol et al. 2023a read 40 to 60 m from their grid for cumulus based at 1,750 m, so most of the width is thin cloud at the rim, not the Sun. Mol et al. 2023b find about 50 m for the clear rim (both read).

Run on the CPU (`cargo run --release -p stw-clouds --example shadow_truth -- --snapshot FILE --el DEG --km 24`): four lines over the valley, clouds of 2012-06-25. "Truth" is a march of 10 m footprint averaged over the Sun's disc.

| Map | 21 UTC, Sun 45 deg: median edge / mean light / mean error | 20 UTC, Sun 60 deg |
|---|---|---|
| Truth | 240 m / 0.763 / 0 | 170 m / 0.771 / 0 |
| 94 m texel, 94 m footprint (before) | 290 m / 0.776 / 0.0165 | 220 m / 0.786 / 0.0185 |
| **94 m texel, 47 m footprint (now)** | 300 m / 0.767 / 0.0066 | 170 m / 0.775 / 0.0072 |
| 94 m texel, 23 m footprint | 300 m / 0.764 / 0.0046 | 170 m / 0.772 / 0.0059 |
| 47 m texel, 47 m footprint | 230 m / 0.767 / 0.0057 | 160 m / 0.775 / 0.0054 |
| 47 m texel, 23 m footprint | 230 m / 0.764 / 0.0035 | 170 m / 0.773 / 0.0036 |

Only 16 to 22 edges per column, so the medians are rough: an earlier run over 48 km at 21 UTC gave 90 m for the truth and 230 m for the map of before. The mean error is the firmer number.

- The footprint cost most of the accuracy, not the texel. Halving it took 60% off the error for 0.003 to 0.007 ms (`clouds.shadow` p50, RTX PRO 4500, shared).
- A second, finer map is not worth its memory and time now: four times the texels would gain another 0.001 to 0.002.
- The engine's clouds have wider rims than Mol et al. measured (40 to 60 m). That is a matter of the cloud shapes, not of the map.

## Who reads the shadow

There is one lookup of the map, in `lighting-gi/shaders/sun_vis.slang`, and it reaches terrain, conifers, broadleaf trees, shrubs, grass, wetland, lakes and rivers through `light.sun_vis` (found by searching all shaders, read in half of them). Exceptions, all with their owners:

- Falls: a jet clear of the cliff ignores the cloud (`falls.slang`, read). Note to one-light.
- Haze: no cloud shadow on the swarm branch. air-rays (ADR 0305) and goldenhour (ADR 0132) add it from the same placement.
- Found by hold-cloudlight, not checked here: mountains mirrored in a lake have no cloud shadow, and snow glints take it twice.

## Sources

- He et al. 2024, Atmos. Chem. Phys. 24, 11391, https://doi.org/10.5194/acp-24-11391-2024
- Mol et al. 2023a, Observed patterns of surface solar irradiance under cloudy and clear-sky conditions, https://arxiv.org/abs/2307.06980
- Mol et al. 2023b, Reconciling observations of solar irradiance variability with cloud size distributions, https://arxiv.org/abs/2209.10284
- Atmos. Chem. Phys. 26, 5727 (2026), https://acp.copernicus.org/articles/26/5727/2026/
