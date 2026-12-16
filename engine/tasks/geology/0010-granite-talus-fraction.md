---
id: geology-0010
layer: geology
title: Rock fraction f for granite slabs and talus (measured bare share times a rock-vs-soil split)
status: deferred
owner: claude-agent-terrain5
branch: geology/0010-granite-talus-fraction
claimed_at: 2026-12-12
depends: [geology-0006]
metric: Lone Peak rank corr(f, lidar bare share) on held-out 2018 tiles (now -0.31); bench/mountains vv009/vv001 exposure-matched scores (with forest1, geology-0008)
---

## Goal

Make `geology.rock` f agree with the bare granite and talus at Lone Peak and on the Cottonwood faces. f is currently min(NDVI bare, cliff share), and the cliff share counts only samples steeper than 47 deg. That excludes slabs and talus.

## Context (geology-0006)

Independent 2018 Central QL1 lidar (`chm1m_2018` on the pod, 8 tiles, 433-436 E by 4485-4487 N), 5,694 cells, field v21q:
- f mean 0.174 against a measured bare share (canopy at most 0.5 m) of 0.66.
- f is 0.03 on cells over 0.8 bare.
- Rank correlation of f with bare: -0.31.

The cause is the definition of f, not the height source: the 1 m cliff share moved f only from 0.168 to 0.174.

Bare is not rock. Bare ground includes grass, meadow and scree soil, so a rock-vs-soil split is needed. Candidate signals:
- lidar return intensity;
- NAIP NIR/red and summer NDVI at 1 m;
- 1 m roughness;
- the lidar ground-return share.

## Plan

1. Labels: measured bare share per 38 m cell from 2018 QL1 (Lone), plus the 2013 tiles already in `chm1m`.
2. Rock-vs-soil split, fitted on train tiles against an independent rock label (bright in NAIP, low NDVI).
3. f = bare x P(rock | bare) where lidar exists; the fitted rule elsewhere. Masks keep exact counts (ADR 0025 decision 10).
4. Validate on held-out tiles and against forest1's vv009/vv001 exposure-matched scores. geology-0008 handles brightness; this task handles extent.

## Acceptance

- Held-out rank correlation of f with lidar bare share is above +0.4.
- f on cells over 0.8 bare with low NDVI is at least 0.5.
- No rise of f on grass: on cells with summer NDVI above 0.4, f mean rises by no more than 0.02.
- vv009/vv001 scorecard not worse. Owner-view 8-16 px band at lone reported.
- Rule 4: mask counts exact; any field mean change explained.

## Result and deferral (terrain5, 2026-12-12, lead decision)

Parked: the NAIP rock share passes on the Lone tiles it was tuned on and fails held out.
- Branch: geology/0010-granite-talus-fraction (dd4d617c).
- Tools: `naip_rock.py`, plus `build_rock.py --rock-share` (modes raise and replace).
- Data on the pod: grids in /workspace/stw/derived/geology/naip2016 and naip2018; per-cell shares in naip_cells.npz.

**Method:** a NAIP pixel counts as rock if NDVI < 0.12 and it is lit. It must be bare in both 2016 (July, 1 m) and 2018 (August, 0.6 m). Only bedrock cells change.

**Calibration against lidar classes:**
- Canopy columns read as rock: 0.28 at Lone, 0.08 on the front.
- Bare columns read as rock: 0.74 at Lone, 0.48 on the front.

**Lone, 2018 QL1 lidar:**

| Tile set | v21q | v22a (raise) | v22c (replace where lit >= 0.6) |
|---|---|---|---|
| Rank corr(f, bare), tuned half | | 0.34 | 0.46 |
| Rank corr(f, bare), held-out half | -0.34 | 0.09 | 0.15 |

On the held-out half:
- f on cells over 0.8 bare: 0.03 -> 0.51.
- f on canopy cells: 0.095 -> 0.124. So rock is added in forest.

**Grass check** (June NDVI > 0.4 cells; the limit is +0.02):

| Region | Change in f |
|---|---|
| Front | +0.028 to +0.029 |
| Lone | +0.041 to +0.042 |

A first trial that replaced f everywhere from 2018 only scored rank corr 0.41 over all Lone tiles, with grass at +0.045.

**Why it fails:** NAIP NDVI can't tell rock from tan soil, dry grass, or canopy edges and shadow at 2.4 m. Saturation separates grey granite (< 0.15) but not quartzite or carbonate (0.18 to 0.25), which overlap soil (0.22 to 0.4).

## Next step (when reopened)

Use 1 m lidar roughness and slope as the rock-vs-soil signal: talus and slabs are rough or steep, soil and grass are smooth and gentle.
- Fit it on hand-labelled NAIP chips (evaluation-only labels) with a spatial holdout, combined with the NAIP share and capped by lidar canopy bare where a CHM exists.
- CPU only. The 1 m DTMs are cached on the pod (/workspace/stw/tmp/g6_dtm).
- Validate on held-out Lone tiles and on the front grass check.
