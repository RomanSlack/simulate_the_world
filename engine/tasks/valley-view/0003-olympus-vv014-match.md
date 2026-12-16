---
id: valley-view-0003
layer: valley-view
title: Mount Olympus matches photo vv014 (trees, rock, lighting), long hill-climb
status: claimed
owner: lead
branch:
claimed_at: 2026-12-11
depends: [terrain-0018, trees-conifer-0016]
metric: valley-view/vv014_match (per-region Lab, shading p95/p5, shadow IoU, silhouette px, owner score)
---

## Goal

See [docs/goals/olympus-vv014.md](../../docs/goals/olympus-vv014.md). The owner (2026-12-11): hill-climb until Olympus looks like vv014; trees, rock and lighting. Expected to take many hours or days; keep it open until the side-by-side is indistinguishable.

## Work streams (each its own task and agent; the lead keeps this file current)

1. Pose: resect vv014's camera from the skyline against lidar (terrain-0018, lidar1).
2. Shape: viewshed lidar pages v4 (terrain-0018, lidar1).
3. Rock: exposed quartzite on steep ground, from slope/lidar/geology, with a rock material (terrain or materials, new task).
4. Trees: dense conifer and maple cover, crown transmission, spires at the 1 px scale (trees-conifer-0016 and next).
5. Lighting: terrain cast shadows and sky occlusion on distant slopes (lighting, new task).
6. Scorecard: one script that renders the matched view and scores it against vv014 with region masks; every merge reports it.

## Acceptance

Owner score of 9 or more on the side-by-side; per-region Lab within 3 dE; shading p95/p5 within 25% of the photo; shadow IoU 0.7 or more.
