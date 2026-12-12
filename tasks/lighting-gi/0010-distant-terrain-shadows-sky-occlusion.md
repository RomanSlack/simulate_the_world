---
id: lighting-gi-0010
layer: lighting-gi
title: Cast shadows and horizon sky occlusion on terrain at 5 to 25 km (Valley View profile, vv014)
status: claimed
owner: claude-agent-terrain5
branch: lighting-gi/0010-distant-terrain-light
claimed_at: 2026-12-12
depends: [lighting-gi-0002, lighting-gi-0004, terrain-0018]
metric: valley-view/vv014 shading contrast p95/p5 (engine 2.2 to 3.1, photo 12 to 31) and shadow-mask IoU
---

## Goal

vv014 shading contrast p95/p5 is 2.2 to 3.1 in the engine against 12 to 31 in photos. Find what light terrain at 5 to 25 km gets in `apps/stw` (do `lighting.sun`'s horizon pages reach it, at what resolution; is there any sky occlusion) and add what is missing: rib-scale cast shadows and a horizon-based sky visibility so gullies and the couloir go dark. A far-field subset of lighting-gi-0005 (sky visibility from horizon pages only; GTAO stays 0005's).

Also (lead, 2026-12-11): vv014's dark pixels in the engine are dominated by in-scatter (black at 3 km reads Lab 19.9/+4.7/-23.5; engine shadows 21.7/-1.9/-14.4, photo 22.7/-4.7/+3.8). Before tuning, check (1) the solved pose, (2) an independent path-radiance figure (libRadtran or equivalent, sun 21 deg, AOD 0.05), (3) the camera side (D80 in-camera JPEG: `--response camera`, toe and white balance). Fix what is actually wrong.

## Acceptance

- Diagnosis with numbers: which sun-visibility terms reach the vv014 face, horizon texel size there, sky term.
- Shading p95/p5 on the vv014 rock and shade regions within 25% of the photo at the solved pose; shadow IoU vs the photo's shadow mask reported (goal 0.7).
- Budget slice proposed inside ADR 0019 (41.7 ms profile), timed on the L40S with clocks checked; Dive defaults unchanged.
- orbit_shots_check passes; gallery side-by-sides; experiments.jsonl, README log, journal.

## Takeover

2026-12-12: taken over by claude-agent-terrain5 from claude-agent-rock1, at the lead's request (rock1 moved to materials-0008, shrubs and NEON). Branch unchanged. rock1's commits 4e44c69 and 472f560 are in main. Its handover:
- The diagnosis is in the lighting-gi README (2026-12-11 entry).
- The near term and the sky term are profile-only.
- The sky march costs 0.63 ms.
- Next step: bake the near horizon once per data page, since the pages do not depend on the sun.
- Still open: shadow IoU against the photo and the ADR 0019 budget slice.
