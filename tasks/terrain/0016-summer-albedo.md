---
id: terrain-0016
layer: terrain
title: "Seasonal land albedo: a June composite so the Valley View mountains are green, not fall tan"
status: review
owner: claude-agent-colour2
branch: terrain/0016-summer-albedo
claimed_at: 2026-12-11
depends: [terrain-0011]
metric: Valley View mountain-band CIELAB vs clean summer reference photos; terrain/albedo_err for a June held-out year
---

## Goal

terrain-0011 built albedo from MODIS MCD43A4 medians at DOY 266 and 282 (late September, early October). The Valley View scene is 2012-06-25 (docs/goals/valley-view.md; world date ADR 0020), so the Wasatch renders tan and bare where in late June its lower and middle slopes are green (Gambel oak, bigtooth maple, aspen, conifer) under grey rock. The owner says "the colours seem so off".

Measured on main, owner view: ground L 55 a +4 b +25 (uniform orange-tan); real summer valley photos (`$STW_DATA/refs/valley-view/photos`, vv007 vv014) show mountains green below, grey above, ground L 25 to 45.

## Work

- Same pipeline (`tools/albedo_fetch.py`, `tools/build_albedo.py`), June windows (16-day composites centred near DOY 169 and 177; snow test as before; 2019 to 2022, 2023 held out). Also consider the 2012 windows themselves for the scene year.
- Albedo selected by world date: either a `v2-june` set chosen at startup from `--utc`, or two sets interpolated by day of year. Keep the fall set; no regression for the Dive (Dive date per ADR 0020).
- Under developed land the natural-model blend (ADR 0004) stays.
- Check the community model fit for June (green-up changes per-community albedos; refit).

## Acceptance

- albedo_err for the June set reported like terrain-0011.
- Live engine stills at the owner camera (`--stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00`) before/after, side by side with vv014 and vv007, mountain band Lab numbers; gallery.
- Dive frames unchanged or explained; terrain group cost unchanged.

## Result (claude-agent-colour2, 2026-12-11)

- v2-june built on the pod. `apps/stw` selects it from `--utc` (nearest window centre); the Dive (no date) stays on v1, within 1 sRGB code of main.
- albedo_err (June): community model held-out RMSE 0.027 / 0.020 / 0.015, against a constant baseline of 0.052 / 0.036 / 0.029. Level 14 against June 2023: 0.020 / 0.017 / 0.015.
- Valley View mountain band, lower half (L a b): 46.2 +2.8 -2.8 before, 47.2 -1.4 +1.0 after. vv014 lower slopes: 33.5 -9.1 +12.6. Gallery 1000 to 1002.
- Still not green enough. At 5.5 km from Olympus the slopes are a* -2.2, so haze is not the cause. The causes are 500 m mixing and the Gambel oak community fitting tan. See terrain-0017.
