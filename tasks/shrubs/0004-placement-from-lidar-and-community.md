---
id: shrubs-0004
layer: shrubs
title: Placement from lidar heights and the community (oak, maple, mahogany, sage)
status: open
owner:
branch:
claimed_at:
depends: [shrubs-0002, data-pipeline-0012, ecology-0005]
metric: shrubs/vv014_lower_tan_share, shrubs/vv014_clump_band
---

## Goal

Read lidar_canopy v2's height histogram and ecology's community per cell: clump sizes from the 0.5-1, 1-2, 2-3 and 3-6 m classes, species from the community. The 3-6 m class counts as shrub in oak and maple communities (ADR 0031).

## Acceptance criteria

- Per-cell drawn cover within 0.03 of the lidar share (CPU twin over the HLS box).
- vv014 clump band energy (2 to 8 px, lower slopes) within 0.7 to 1.4 of the photo.
- Rule 4 debt from trees-conifer-0024 (ADR 0031 point 5): on class 1 (stand on rock) the stand's crown colour clamps on 20.8% of pixels at vv014 (v18), and the class 1 mean sits 3 to 7% over the no-forest reference (linear 1.068 / 1.029 / 1.047): where the clamp hits, the non-tree rest share (1 - f - tree) renders as rock. Once shrubs draws that share on class 1 and the stand's target drops it, the class 1 mean must be within 1% of no-forest at vv014 and the clamp share near 0 (stand debug mode 4). trees-conifer-0027 tried dark patches from the stand and was rejected on the look (gallery 1109).
- Shade budget (trees-conifer-0028): a lidar ray-cast at the vv014 sun (elevation 21.2, azimuth 282.9; 4 face tiles, 1,329 class 1 cells) puts 0.370 of lit ground in shadow with all casters but 0.297 with trees over 3 m only, so shrubs (0.5 to 3 m) cast about 0.07. With the CHM-measured crown shape, the stand's tree crowns cast 0.349 (per cover bin 0.102 / 0.293 / 0.498 / 0.714 against trees-only 0.117 / 0.253 / 0.399 / 0.579), which partly stands in for the missing shrub shadow. When shrubs cast shadows on class 1, the stand's tree shade must drop by about 0.07 so the total stays near 0.370: check the total and the trees-only share per bin with `layers/trees-conifer/tools/shadow_direct_lidar.py` (column 10 is trees only) and `shadow_model_vs_lidar.py`.
