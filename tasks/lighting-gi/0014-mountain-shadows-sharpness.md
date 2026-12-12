---
id: lighting-gi-0014
layer: lighting-gi
title: Mountain shadows from the valley feel off or not sharp enough; measure why, then fix
status: review
owner: claude-agent-shadow1
branch: lighting-gi/0014-mountain-shadows
claimed_at: 2026-12-12
depends: [lighting-gi-0010]
metric: owner-view shadow edge width (px, 10-90%) and boundary error (px) vs a CPU ray-cast reference with the 0.53 deg disc; shade/sun ratio on the range
---

## Goal

The owner says the shadows on the mountains in the Valley View owner view "feel off or not
sharp enough" (stand 40.701214,-111.858794,156, eye 2 m; 2012-06-25T21:00 UTC, also
2012-06-26T01:45 and 02:30 UTC). Find out why with measurements, then fix it inside the
budgets (ADR 0019 Valley View profile).

## Hypotheses (separated cheapest first, none assumed)

1. Cast-shadow edges: horizon pages (16 sectors) and the near march vs a CPU ray cast of the
   engine's own heights toward the real sun disc (0.53 deg). Edge width (px) and boundary
   position error (px).
2. Shade contrast: sunlit vs shaded radiance on the faces (sky and bounce fill), against
   the scorecard photos (vv001, vv009, vv014) under ADR 0035 conditions.
3. Relief shading at 10 to 25 km: normal prefiltering (ADR 0010) and the normal tiles
   flattening gully self-shading.
4. Anything else found (missing mid-range casters, tree shadows on slopes).

## Acceptance

- Each cause's share reported with numbers before any fix.
- Fix within the layer budgets; orbit_shots_check 6/6; vv014, vv001, vv009 scores not worse.
- Before/after crops of the owner view at 15:00 MDT and golden hour in the gallery.

## Notes

Cloud shadows on the ground belong to clouds-0016, not here.

## Result (2026-12-12, claude-agent-shadow1)

Shares, owner view, sun-facing range pixels, against the CPU ray cast (footprint-filtered):

| Cause | Measured | Share of what looks off |
|---|---|---|
| 1. Edge sharpness (penumbra) | 10-90% width 0.32 px engine vs 0.08 px reference; boundaries of engine shadows sit on reference boundaries (p90 0 px) | none: edges are already sub-pixel |
| 1b. Missing cast shadow | shadow amount 20:30: 4.85% ref vs 2.36% main; 19:45: 3.43% vs 1.38%; 15:00: 0.31% vs 0.01% | the cast-shadow gap: about half missing at golden hour, all of it (but tiny) at 15:00 |
| 1c. Unfinished pages in stills | `--warm 90` stills show 19% of the reference (pages finish at frame 234) | every earlier owner-view still and the bench/mountains renders (`--warm 64`) |
| 2. Shade fill | sky/sun irradiance 0.10 to 0.16 (clear-sky range 0.1 to 0.2); scorecard dark ends vv001 1.08, vv009 0.66, vv014 1.49 (the last explained by the photo's encoding, trees-conifer-0031) | no consistent excess fill found |
| 3. Normal prefiltering at 10-25 km | engine terrain.normal vs data footprint normal: corr 0.93-0.96, spread 0.89-0.94 | about 10% of relief spread |

Fix kept: finer view-targeted horizon pages (apps/stw/src/horizon.rs), shadow amount 0.49 to 0.61 of the reference at 20:30, 0.40 to 0.51 at 19:45, horizon job p99 unchanged (1.83 vs 1.92 ms L40S), pages converge in 393 frames instead of 234.

Open, not done here:
- The remaining gap (0.61 vs the representation's ceiling of about 0.7, and 0.7 vs 1): finer pages over more of the range need more page slots (OUT_PAGES 128, descriptor cap 128) and a cheaper page job.
- Stills and scorecards should warm until the horizon stats settle (about 400 frames now) or wait on the horizon counters; bench owner's call.
- vv001's flatness (relief 4-16 px 0.56 of the photo) is not the normals (point 3) or cast shadow (sun 35 deg); albedo contrast and haze are the remaining suspects (geology, atmosphere).
