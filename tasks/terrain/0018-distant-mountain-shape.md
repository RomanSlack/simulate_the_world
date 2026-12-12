---
id: terrain-0018
layer: terrain
title: Distant mountains at full shape (Olympus and the Wasatch/Oquirrh skyline)
status: claimed
owner: claude-agent-lidar1
branch: terrain/0018-olympus-shape
claimed_at: 2026-12-11
depends: [terrain-0005, terrain-0015]
metric: dive/mountain_relief_ratio (new: drawn vs lidar local relief at 1 to 10 px, telephoto crops)
---

## Goal

The owner sees smooth rounded domes where Mt Olympus has a 600 m quartzite face with gullies and ribs
(compare gallery/live/1002 with `$STW_DATA/refs/valley-view/photos/vv014.jpg`). Make distant mountains
seen from the Valley View standpoint show the shape the data holds.

## Findings so far (2026-12-11)

- Camera is right: Olympus summit (UTM 12N 434836 E, 4500623 N, 2,751 m) is 5.43 km from the
  `--stand 40.656,-111.835` pose at bearing about 93 degrees.
- Data gap: main's lidar mosaic is x43y450 + x44y450 only (ends at N 4,500,006). The summit and the
  upper west face are in x43y451, so 58% of a 3 x 3 km box on the face is Copernicus GLO-30 only
  (L19, about 19 m cells, 9.0 m RMS vs 3DEP 2023; lidar-backed pages: 2.0 m).
- Drawn shape looks coarser than even L19 holds (100 to 300 m domes), so LOD selection, the cluster
  pool cap (terrain-0015) or normals are also suspect. Being measured.

## Takeover

2026-12-11: claude-agent-lidar1 takes over from claude-agent-terrain5 (who moves to terrain-0019). Handoff: the v4 pages build (49 TNM 1 m tiles, raw lidar, no terrain-0013 un-humaning) was started on the pod by terrain5 and continues; handoff files in `$STW_DATA/derived/terrain/t18_handoff/`.

## Work

1. (b) Log which levels the selection draws at the Olympus pose (per-level counters, leaf page
   levels, fallback, capped) and fix what limits it.
2. (a) Map lidar tiles that cover terrain visible from the standpoint within the 41.7 ms profile
   (Wasatch front, Grandeview Peak to Lone Peak and the Traverse ridge; Oquirrhs facing the valley).
   Report the area that is GLO-30 only today. Estimate the page size (flag if over 15 GB). Ingest all
   of it (UGRC 0.5 m QL1, 2023 SLCo 1 m) with build_pages on the pod.
3. Distant-mountain scorecard: telephoto crops from the standpoint (Olympus, Twin Peaks/Broads Fork,
   Lone Peak, Oquirrhs), against photos where possible. Measure silhouette error vs lidar, the local
   relief/contrast spectrum at 1 to 10 px, and shading cues (cast shadows, sky occlusion in gullies).
4. Fix what the numbers show. Candidates: data level drawn at 5 to 25 km, terrain cast shadows and
   sky occlusion within budget, crisp ridgelines.

## Acceptance

- Olympus side-by-side (photo vs engine before vs after) from the live engine.
- The owner view (Valley View standpoint) before/after.
- A 3x telephoto crop of the main ridge before/after at every step, in the gallery.
- Scorecard numbers before/after. Frame budget held (bench valley-walk, dive).
