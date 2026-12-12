---
id: clouds-0012
layer: clouds
title: Valley View: fair-weather cumulus seen from the valley floor
status: claimed
owner: claude-agent-clouds6
branch: clouds/0012-valley-view-cumulus
claimed_at: 2026-12-11
depends: []
metric: cloud cover and base height vs ERA5 21 UTC; judge score of cloud crops vs cumulus photos
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

Scattered summer cumulus over the valley at 15:00 MDT that look real from the ground: rounded, sharp sunlit tops, darker flat bases at the measured base height, silver lining near the sun, cloud shadows on the ranges. S15 found the current clouds read as stacked flat slabs with vertical walls from the ground (2D coverage extruded by a profile; erosion fades at km footprints). Fix the density model for this view, using ERA5 for 2012-06-25 21 UTC (ingest that hour) for where and how much, and generated detail below it.

## Acceptance

- Cover fraction and base height in view vs ERA5 (and vs the ISCCP or GOES record for the hour if reachable).
- Judge set metrics on cloud crops vs a set of real fair-weather cumulus photos; contact sheets in the gallery.
- Cost within the Valley View profile slice (ADR 0019), Dive default not regressed; clouds-0003 path-traced references used where they apply.

## Result (claude-agent-clouds6, 2026-12-11)

- **Real sky at 21 UTC.** KSLC 2153Z: FEW090 BKN120, TCU distant N E S (a mid-level deck, about 4.9 km MSL). ERA5 has 0.11 cover at the node and 0.24 in the box (mid 0.12, high 0.17). Nearest hour where ERA5 and the METAR agree on "some clouds": 19 UTC (box 0.20; METAR FEW095 SCT130). Per the lead's direction call, the date and hour are kept. Fair-weather cumulus are generated from ERA5's 21 UTC boundary-layer fields (`era5-2012-06-25T21-blcu`, `pipeline/clouds/bl_cumulus.py`). Bases are at the LCL, 5.6 km ellipsoidal (about 4.3 km above the valley). The cover rule is provisional. The ERA5 mid deck is omitted on purpose.
- **Data metric** (`valley_view metrics`, original T21 snapshot, fine shapes). Generated vs ERA5 total cover: 0.21 vs 0.20 (ring 0 to 20 km), 0.23 vs 0.25 (ring 20 to 60 km), 0.28 vs 0.27 (view sector). Generated base median 5.4 km vs source cover-weighted 6.2 km (sector).
- **Look metrics.** Judge, 32 crops vs 54 CC photos, before/after:

  | Metric | Before | After |
  |---|---|---|
  | cmmd_clip | 3.01 | 2.60 |
  | fd_clip | 0.552 | 0.486 |
  | fd_siglip | 0.555 | 0.447 |
  | fid_inception | 277 | 210 |
  | fd_dino | 1.66 | 1.63 |
  | kid_dino | 2.38 | 2.65 (worse) |

  Sunlit cloud / sky luminance went from 2.4 to 5.7; the photos measure 6.0.
- **Cost.** Profile `clouds` group p99: 2.81 ms on the L40S (default settings 1.55) and 5.89 ms on the 4070 SUPER (desktop in use; clocks logged). Whole-frame GPU p99 on the 4070 SUPER was 7.6 ms, far inside 41.7 ms. The Dive default is unchanged: all new paths are off by default and `cargo test -p stw-clouds` passes, including GPU parity with fine shapes on.
- **Not done or unproven:**
  - Cloud shadows on the ranges (needs a clouds shadow output; ADR).
  - Overhead undersides look smooth.
  - Bright speckle near the horizon.
  - Aerial perspective magnitude not measured.
  - The fine-shape mean extinction is not calibrated (2.4x coarse), which is why it is opt-in.
  - Dive stills and `orbit_shots_check` were not rerun.
