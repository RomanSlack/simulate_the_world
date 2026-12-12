---
id: snow-ice-0002
layer: snow-ice
title: Fresh 30 cm snow on the Valley View scene at sunrise, then a snow photo scorecard
status: review
owner: claude-agent-snow2
branch: snow-ice/0002-fresh-snow-valley
claimed_at: 2026-12-12
depends: [snow-ice-0001]
metric: bench/snow (new): sunlit/shade snow ratio and shade blueness vs reference photos; first live shots today
---

## Goal

Owner request (2026-12-12): the Valley View scene on a winter morning just after about 1 ft (30 cm) of new snow, at sunrise, "this afternoon". Then hill-climb it against reference photos of the Salt Lake Valley and the Wasatch after fresh snow.

## Deliverables, in order

1. Today: three live-engine (`apps/stw --headless`) shots at the owner pose (`--stand 40.701214,-111.858794,156,2 --eye 2`) on a sourced real post-storm date (winter 2012-13, NOAA GHCN-Daily SLC airport and SNODAS): sunrise (owner heading, backlit Wasatch), Wasatch sunset alpenglow (west faces lit), sunrise facing west at the Oquirrhs. Gallery with honest captions.
2. 5 to 10 evaluation-only reference photos (CC or public domain, `bench/references/`, manifest with licence and author) of the valley and Wasatch front after fresh snow, low sun.
3. `bench/snow` scorecard in the style of `bench/mountains` (ADR 0035 photo-day conditions, exposure-matched luminance) with snow terms: sunlit vs shade snow ratio, shade blueness, snow on trees vs dark trunks and crowns, rock through on steep faces, sparkle, burial of grass and shrubs.
4. Climb one measured change at a time; every attempt in `layers/snow-ice/experiments.jsonl`.

## Acceptance

- Three shots in `gallery/2026-12-12/` with captions naming what is wrong.
- Scorecard runs in one command on at least 3 reference photos and reports the snow terms.
- Each kept change moves a scorecard term beyond noise; regressions reported.
- Snow depth varies with elevation and aspect from data (SNODAS), fresh-snow albedo about 0.9 visible with a sourced spectral shape; rules 4 and 9 respected.

## Status (2026-12-12, end of first session)

Done: three shots and v2 (gallery 1450 to 1458), bench/snow scorecard with 10 references, snow apart from soil detail, micro-relief, shedding at any cover, ADR 0038 accepted, snow_ice.ground, grass burial; merge checks within noise. Next (separate tasks): the stand reads snow_ice.ground (forest1), broadleaf leaf-off, wind scouring of ridges, sparkle, snow-aware metering (camera-optics), alpenglow sun colour (atmosphere, pending the libRadtran comparison).
