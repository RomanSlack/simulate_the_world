---
id: terrain-0037
layer: terrain
title: Placeholder and smeared terrain outside the Dive data region, seen from 1,000 to 60 km (clouds off)
status: open
owner:
branch:
claimed_at:
depends: []
metric: visual; clouds-off nadir stills at 1,000, 300 and 60 km over Colorado (38.5 N, 106.0 W) and the Uintas (40.9 N, 110.6 W) show no flat placeholder colour and no resolution step
---

## Goal
Found by clouds-0021 (orbit-cloud scorecard, gallery 2026-12-12/2153, clouds off, live engine, L40S, 960x540, 2026-10-01T22:30 and 2012-06-25T18:00):
1. **Colorado, 300 km nadir:** a flat dark-blue square, about 100 km across, at the view centre, with a ragged edge. It is probably a terrain level whose pages are missing there, drawn in a placeholder colour (rule 9: a flat colour needs a label and an open task; this is that task). At 1,000 km the land east of about 108 W is a smooth beige smear, and at 60 km the frame is nearly uniform blue-grey.
2. **Uintas, 300 km and 60 km nadir:** the eastern half of the frame (east of about 110.5 W) is a blurry beige smear, while the Wasatch side is crisp. It looks like a coarse level stretched where finer pages are not built.

Both read as cloud from orbit, so they also corrupt cloud evaluation outside the Dive area. clouds-0021 moved its scorecard spot to the Dive target for that reason.

## Acceptance
- Root cause stated: which level or pages are missing or placeholder-coloured, and the data region's extent.
- Outside the high-resolution region, terrain falls back to the finest built level, with prefiltered detail and no flat colour. Or the region boundary is documented, with a labelled placeholder and the plan to extend it.
- Reproduce with `layers/clouds/tools/orbit/stack.sh` (clouds-off renders in `OUT/TAG/off/`): `SPOT=colorado LAT=38.5 LON=-106.0 UTC=2026-10-01T22:30 SNAP=era5-2026-10-01T22`, or `SPOT=uintas LAT=40.9 LON=-110.6`.

## Notes
- Not a clouds artifact: the frames come from `apps/stw` without `--clouds`.
