---
id: terrain-0039
layer: terrain
title: Morph for nodes selected coarser by the incidence split, and 1 px sky specks along shaded ridge edges
status: open
owner:
branch:
claimed_at:
depends: []
metric: sky_holes.py count at vv001 (no-albedo render); pop_px_p99 on dive-orbit-to-valley and valley-walk
---

## Goal

Two leftovers of geology-0014's incidence-aware split (select.slang, `g = clamp(k c, 0.25, 1)`). Both are in terrain.slang (vertex morph, skirts): rock1's area.

1. **Morph.** A node selected with g < 1 sits at d / D1 < g of its parent's morph distance, so with g <= 0.6 its vertices never morph (m = 0). Level transitions on grazing ground pop, and coarse-fine boundaries rely on skirts, as fallbacks already do. The fix is a morph distance carrying g as a function of the vertex alone, so that shared vertices agree.
2. **Specks.** `layers/geology/tools/sky_holes.py` (sky-coloured pixels in pieces not connected to the top sky) on no-albedo renders, L40S, --warm 400:
   - vv001: main 1,801 px; with the split 1,166 px in 989 pieces, 1 px each, along ridge edges in shade. Gallery crop: out/g14/holezoom.png, reproducible with `run2.sh` in the geology-0014 notes.
   - vv009: 18 px. vv014: 13 px.
   They look like slivers at cluster edges seen against a farther face, not open holes. They may share a cause with rock1's black slivers at LOD boundaries.

## Acceptance

- sky_holes at vv001 under 100 px, with no larger hole.
- Pop p99 unchanged or better.
- CPU/GPU compare exact.
