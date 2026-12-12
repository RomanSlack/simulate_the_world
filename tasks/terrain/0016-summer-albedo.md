---
id: terrain-0016
layer: terrain
title: "Seasonal land albedo: a June composite so the Valley View mountains are green, not fall tan"
status: claimed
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
