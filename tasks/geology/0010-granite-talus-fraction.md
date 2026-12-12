---
id: geology-0010
layer: geology
title: Rock fraction f for granite slabs and talus (measured bare share times a rock-vs-soil split)
status: claimed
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
