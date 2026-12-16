---
id: geology-0014
layer: geology
title: Rock faces and ridges read as rock from 2 to 20 km (measure where relief is lost, then add measured-geology detail)
status: claimed
owner: claude-agent-rockrelief
branch: geology/0014-rock-reads-at-range
claimed_at: 2026-12-12
depends: [terrain-0026, geology-0001]
metric: bench/mountains rock-class texture 2-8 px (class_gaps.py) vv001 0.35 of photo -> toward 1; score.py relief 4-16 px vv001 0.56 of photo
---

## Goal

Owner (2026-12-12): "on the mountains we might just need to make more detailed or add detail on top of them to make them less blobby; the shape is right but clearly from a distance on Mt Olympus the ridges do not read as actual rocks."

Rock faces and ridgelines that read as rock from 2 to 20 km (ledges, bedding, joints, buttresses, chutes, talus aprons, crisp silhouettes), while the large shape stays the measured terrain.

## Plan

1. Measure first where detail is lost: does the 0.75 m (L23) lidar reach the screen at vv014, vv001, vv009 (terrain levels, normal tiles, footprint prefilter, ADR 0010)? Band-by-band luminance and normal power of the render against the photo and against a CPU shading of the 1 m DEM at the same pose. If the data is there but filtered away, fix that first.
2. Then add sub-data geological detail only where it is missing, driven by the mapped geology (bedding attitudes, joint spacing from UGS maps), keeping the cell mean (rule 4), prefiltered.
3. Climb one measured change at a time (vv014, vv001, vv009 relief and rock texture; owner-view crops; frame budget; orbit_shots_check 6/6).

## Acceptance

- Each loss source reported with its share before any fix.
- Rock-class texture 2-8 px and relief 4-16 px move toward the photo on vv001 and vv014 without worsening vv009.
- Rock mean within 2% (rule 4); no shimmer (ADR 0010); geology slice respected (L40S p50 reported).
- Gallery: photo / before / after crops of the Olympus ridges at vv014 and the owner view.

## Notes

Shares files with terrain5 (geology-0010) and forest1 (trees-conifer-0032, rock_unmix class-1 anchor, which ships with the contrast fix). forest1 handoff: within-rock NAIP albedo is about 1% log-Y std per octave at 1.2 to 19 m; rock-class mixing about 0.04 and relief shading about 0.04 per octave (layers/geology/tools/rock_albedo_spectrum.py on trees-conifer/0032).

## Step 1 result (2026-12-12, claude-agent-rockrelief)

- vv014: the lidar reaches the screen (DTM vs engine normals, band power 1.00 to 1.04 at 0.5 to 16 px). Its gap is not geometry delivery.
- vv001 and vv009: the cluster pool filled with valley floor seen at grazing incidence, and the far faces were drawn from coarse stand-ins (vv001: level 17, 14.9k stand-ins).
  - Fixed with an incidence-aware split (terrain select.slang/select.rs). vv001 now has 0 stand-ins, vv009 3.5k to 0, owner view 74k to 8k clusters, and terrain time down.
  - Follow-ups filed: terrain-0038 (eviction by usefulness), terrain-0039 (morph with g, 1 px ridge specks).
- Scores, main / anchor / anchor + split:
  - vv001 rock texture 2-8 px: 0.44 / 0.36 / 0.54.
  - vv001 relief 4-16 px: 0.571 / 0.525 / 0.615.
- Next: rock/vegetation mixing at 3 to 12 m (vv001 texture about 0.5 in every class), the class-1 cell outlines (geology-0013 family), and sub-data rock relief at vv014.
