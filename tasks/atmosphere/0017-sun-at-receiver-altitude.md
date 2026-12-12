---
id: atmosphere-0017
layer: atmosphere
title: "Direct sun evaluated at the receiving point's altitude (or per scale band), not once at the valley floor"
status: claimed
owner: claude-agent-terrain5
branch: atmosphere/0016-low-sun-band-transmittance
claimed_at: 2026-12-12
depends: []
metric: direct-sun r/g and b/g on 3 km summits at sun elevation 0.5 to 4 deg vs libRadtran at 3.0 km (bench/snow/alpenglow/compare.json)
---

## Goal

At sunrise and sunset the engine lights the 3 km Wasatch summits with the sun as seen from the 1.3 km valley floor. That is about 1.4 times too much air path, so the peaks come out more orange and less blue than real. Evaluate the direct sun (and its tint) at the receiving surface's altitude: per pixel from the transmittance LUT, or at least per scale band or per altitude bucket.

## Evidence (snow-ice-0002, 2026-12-12)

Method: `bench/snow/alpenglow/` (see atmosphere-0016). Today the engine evaluates the sun once per frame at the atmosphere's ground (`ground_altitude_m` 1300; `pos = up * (bottom_radius + 1 m)`) and applies it to every pixel.

| el | summits get (1.3 km beam) | truth at 3.0 km (libRadtran) |
|---|---|---|
| 1.9 deg | r/g 2.37, b/g 0.099 | 2.15, 0.174 |
| 0.7 deg | 3.57, 0.031 | 3.06, 0.023 |

At 1.9 deg that is chromaticity xy (0.476, 0.432) against (0.458, 0.425). This partly cancels atmosphere-0016's too-yellow band error in r/g but leaves b/g too low. Fix both, otherwise fixing one alone shifts the peaks.

Context: the pink of alpenglow on snow is the red direct beam plus blue sky fill on the snow faces. The real direct beam is never pink.

## Acceptance

- Engine sun colour at a 3.0 km receiver within 5% of libRadtran in r/g, at 0.5 to 4 deg.
- The live alpenglow shot (bench/snow/shots.sh alpenglow_plants) rendered before and after, scored with bench/snow/score.py on r_range_156 (shade_blue, sun_shade).
- No frame-time regression beyond noise.
