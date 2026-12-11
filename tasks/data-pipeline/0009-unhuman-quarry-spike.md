---
id: data-pipeline-0009
layer: data-pipeline
title: "Spike: un-human the gravel pit at the Big Cottonwood Canyon mouth"
status: review
owner: claude-agent-data
branch: worktree-agent-ad52a2f351876c825
claimed_at: 2026-12-10
depends: [spikes-s4, terrain-0007]
metric: pipeline/unhuman_holdout_rmse_m
---

## Question

On the S4 quarry (UTM 12N E 433.3 km, N 4,497.1 km; up to 78 m deeper than Copernicus), can we reconstruct plausible natural ground, and how would we know without ground truth?

## Plan

- At least two methods: mask plus inpainting constrained by the terrain-0007 roughness statistics; older data as a guide (2013 lidar).
- Validation without ground truth: hold-out on natural ground with the same mask shape; the 2013 surface as truth for ground dug after 2013; plausibility (roughness, slope, sinks) against a natural ring.
- Code: `pipeline/studies/unhuman/quarry.py`. Results: `pipeline/studies/unhuman/results.json`, gallery `150-data-unhuman-*.png`.

## Results (2026-12-10, claude-agent-data)

Rerun: `cd pipeline/studies && python fetch.py && cd unhuman && python quarry.py` (about 5 min, venv `/data/stw/.venv` plus scikit-image). Numbers from `pipeline/studies/unhuman/results.json`.

**The site.** The pit is mostly recent: between the 2013 lidar and today the ground dropped by up to **82 m** (E 433.3 km, N 4,497.1 km) and was raised by up to 34 m elsewhere (waste piles); 32 ha of the 1.2 x 1.2 km focus box moved by more than 1.5 m. The 2013 surface already contains an older pit complex to the north-west, so **no available DEM shows natural ground here**. NED 1/3 arc-second (2009 release, 10 m) was looked at only as a hillshade: too coarse to show the benches, source date not checked, so not used. The USGS 1:24,000 Draper and Sugar House sheets (1952) exist as scans; digitizing their contours is the only pre-pit source found.

**Mask.** 58.8 ha = epoch change (32 ha) plus a geometric detector (11.4 ha: smooth planes on slopes, quadratic residual over 9 x 9 m below 3 cm, or sharp breaklines), dilated 6 m. The detector is **not usable as is**: it found 0.1% of the recently dug area (fresh pit faces are rough, not smooth), and on the natural terrain-0007 windows it flags 60% of alluvial fan ground, 17% of foothill, 2% of steep, 0.2% of valley floor. Natural fans are as smooth at 9 m as a graded lot. Epoch differencing is the reliable signal, but only for change between collections.

**Methods** (all keep the boundary exact):

| | A biharmonic inpaint | B = A + measured roughness + sink fill | C = 2013 splice + B |
|---|---|---|---|
| idea | thin-plate surface from the ring around the mask (solved at 2 m) | conditional Gaussian field with the terrain-0007 class spectrum (class picked by the ring's median slope: steep), amplitude scaled to the ring's 2-8 m RMS, then closed depressions filled | where ground moved after 2013, use the 2013 surface (feathered 10 m); B on the rest |
| volume put back | 3.47 M m^3 | 3.55 M m^3 | 3.68 M m^3 |
| 2-8 m RMS in mask (natural ring 0.174 m) | 0.052 m | 0.174 m | 0.185 m |
| 8-32 m RMS (ring 0.754 m) | 0.43 m | 0.66 m | 0.81 m |
| median slope (ring 29.5 deg; today 25.4) | 17.1 deg | 20.5 deg | 22.3 deg |
| closed depressions in mask (today 23,400 m^3) | 22,400 m^3 | 0 (by construction) | 5,900 m^3 (2013 pit floor) |

**Validation without ground truth.**

1. *Hold-out on natural ground:* the exact 58.8 ha mask shape placed at 6 natural spots of tile x43y450 (median slope 33 to 40 deg) and reconstructed. RMSE **4.5 to 15.4 m (mean 10.4)** for A and 6.2 to 14.7 m (mean 10.7) for B; bias -5.9 to +2.8 m. Roughness ratio (reconstructed / real) at 2-8 m: A 0.21 to 0.25, B 0.74 to 1.37. Median slope: A within 2.4 deg of the truth; **B too steep by 2.7 to 5.4 deg** (the added 1 to 2 m noise adds slope). Real natural slopes have 1 to 74 m^3 of closed depressions; A creates up to 28,700 m^3 (an inpainted surface across a gully mouth dams it).
2. *2013 truth:* the 44 ha dug or filled after 2013, reconstructed from today's surroundings only and compared with the 2013 surface: RMSE 6.4 m, p95 15 m, bias +0.1 m (A) and +0.2 m (B); slope 14.9 deg (A), 18.0 (B) vs 20.6 deg real.
3. *Plausibility:* B and C match the ring's short-wave roughness; neither matches its slope (20 to 22 vs 29.5 deg), because inpainting a removed hill from its rim makes a gentler surface.

**Verdict.**
- A is obviously fake (smooth blob) and creates sinks. Never ship it alone.
- B passes the statistics it was built to match (spectrum, RMS, no sinks) and still **looks wrong**: the texture is isotropic "orange peel", while every natural slope around it has downslope-aligned gullies and ridges (`150-data-unhuman-holdout.png`). Matching a radial spectrum is necessary, not sufficient. A plausibility metric needs anisotropy and drainage structure (e.g. flow-accumulation statistics, gully spacing), not only the PSD.
- C is the most plausible where the older epoch was natural (the 2013 hill comes back), but it re-imports the pre-2013 pit benches in the north-west. Older data is a strong guide only as far back as it goes.
- No method recovers 100 m scale landforms: 10 m RMSE on hold-outs is the honest size of the error for a 59 ha hole in steep ground.

**Recommended path** (follow-ups for the un-humaning track): epoch differencing for the mask, with the geometric detector retrained per roughness class (or dropped); C where an older collection predates the change; for the rest, inpainting plus a **drainage-aware** generator (stream-power plus hillslope diffusion, seeded by the inpainted surface, research 03 section 4) instead of isotropic noise; and the 1952 topo contours as the large-scale guide for pre-pit ground. Metrics to climb: hold-out RMSE, slope median and p90 error, 2-8 m roughness ratio, closed depressions, plus a new drainage-structure metric.

**Caveats.** The 6 hold-out windows are on steep ground only (the shape is 1.2 km wide; no natural fan or foothill area that large exists in the tile) and one includes the Big Cottonwood road. The ring is 20 to 150 m outside the mask on slopes over 8 deg. One random seed.
