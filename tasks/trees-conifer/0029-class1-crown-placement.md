---
id: trees-conifer-0029
layer: trees-conifer
title: Class 1 crown placement from measured terrain structure (ledges, gullies, slope breaks), not an even sprinkle
status: deferred
owner: claude-agent-forest1
branch: trees-conifer/0029-class1-crown-placement
claimed_at: 2026-12-12
depends: [trees-conifer-0028]
metric: held-out crown pair correlation and curvature-conditioned density (lidar CHM); vv014 look against the photo's ledge and gully clusters
---

## Goal

After 0028 the face's crowns read as an even sprinkle; in the photo they cluster on ledges and in gullies. The lead asked for placement driven by measured structure, with no hand-tuned clustering: where the 2013 CHM puts crowns relative to terrain curvature, slope breaks and ledges, as a placement probability.

## Method

- `tools/crown_terrain_structure.py` (pod): per face tile, the 1 m DTM's descriptors (TPI at 3, 7 and 15 m, slope over 5 m, slope break against 31 m), class 1 windows, each cell's crown density and the crown tops.
- `tools/crown_structure_fit.py`: density ratio by descriptor bin on train tiles, a joint placement weight per cell (rule 4: each cell keeps its count), checked on held-out tiles.

## Acceptance

- On held-out tiles: the weight reproduces the curvature-conditioned density and moves the pair correlation of placed crowns toward the real tops' (against plain cell-density Poisson).
- Rule 4: class 1 mean vs no forest within 1%, the cell crown count unchanged in expectation.
- vv014 A/B against gallery 1110; cost of the extra lookup measured.

## Result (parked 2026-12-12, lead: priority moved to the valley mountains)

Measured on 6 face tiles (3 train, 3 held out, 40,662 crown tops). Within class 1 cells the real crowns are not clustered beyond their 2 m spacing: pair correlation 0.97 to 1.03 at 4 to 48 m against a Poisson field at each cell's own density. The photo's clusters are therefore not a within-cell placement effect in the lidar; they sit at the 38 m cell scale or above (already in the per-cell cover) or come from visibility and shading. The structure signal that exists is at 7 m: hollows hold 3.6x the crown density of convex ribs, and locally steeper risers 2.6x that of benches. A TPI-7 x slope-break weight reproduces this on the held-out tiles but leaves pair correlation unchanged. TPI and curvature at 30 and 100 m carry almost nothing. Interpolation bias under crowns is not ruled out: ground returns at crown tops are 3 to 13% below controls shifted 10 to 20 m. Details in `layers/trees-conifer/experiments.jsonl`. Not worth an engine change now; reopen only with a visibility hypothesis.
