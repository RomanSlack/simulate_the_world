---
id: data-pipeline-0006
layer: data-pipeline
title: Fuse stage: per-collection bias on stable ground, feathered blending
status: review
owner: claude-agent-pipe2
branch: data-pipeline/0006-fuse-seams
claimed_at: 2026-12-11
depends: [data-pipeline-0003]
metric: pipeline/seam_step_m
---

## Goal

`pipeline/fuse/`: blend overlapping elevation collections into one surface per level, removing each collection's vertical bias (and Copernicus's horizontal shift) estimated on stable surfaces, with a feathered transition instead of a hard seam.

## Context

S4: the 2020 QL1 and 2023 Salt Lake County lidar disagree by 11 cm on flat pavement (NMAD 2.8 cm) after correct geoid handling; Copernicus sits about 2 m off the lidar horizontally and +1.05 m vertically on open valley ground. 2026-12-10 studies: the 2013 Wasatch collection covers the same tile, so tile x43y450 has three collections. Stable surfaces: pavement and buildings are human but they do not move between epochs, which makes them the best control we have (use them for bias only, never as terrain).

## Acceptance criteria

- `pipeline/seam_step_m`: median step across each collection boundary on stable surfaces <= 0.02 m (from 0.11 m), with the bias table written to the build manifest.
- The epoch-change mask (ground that moved between collections, e.g. the gravel pit, 81 m) is excluded from bias estimation and handed to the un-human stage.
- No visible seam in a 1 m hillshade across the 2020/2023 boundary (gallery image). No em-dashes.

## Results (2026-12-11, claude-agent-pipe2)

Rerun: `pipeline/fuse/pod_run.sh` via `tools/remote` (header has the exact command), or locally `python -I pipeline/run.py fuse.lidar` then `fuse.copernicus`, `tile.s4 fused`, `fuse.figures <dir> 3200 4480 8200 3850 5500 3870`. Numbers from `$STW_DATA/derived/fuse/x43y450/fuse.json` and `copernicus.json`; method in pipeline/README.md, "Fuse as built".

| Criterion | Result |
|---|---|
| `pipeline/seam_step_m` <= 0.02 m, bias table in the build manifest | **Pass: 0.111 to 0.000 m** (2023 vs 2020, pavement, 3,699 samples; bias fitted on the other half of a 200 m checkerboard). Per 250 m square: pavement 0.7 cm median (6 squares), flat ground 2.1 cm median, 7.0 cm p90 (44 squares). Other pairs: 2023 vs 2013 -0.003 m, 2020 vs 2013 -0.004 m. Bias table, shifts, mask version and the fused raster's sha256 are in `s4-lidar1m-x43y450-fused/manifest.json` (`fuse`) |
| Epoch-change mask excluded from bias, handed to un-human | **Pass:** `change.tif` (bit 0 2013 vs newer: 112.4 ha, up to 82.2 m at the pit; bit 1 2020 vs 2023: 1.4 ha), version `x43y450-epoch-change-cdab0514c4ff` in the manifest; stable samples never overlap it (unit test) |
| No visible seam in a 1 m hillshade | **Pass by eye:** gallery `321-data-fuse-seam-hillshade.jpg` and `321-data-fuse-seam-zoom.png`, rendered from the packaged pages: the unfused build shows the seam as a line and a row of steps, the fused build shows none |

Also measured: the 2013 collection is 0.94 m off horizontally (shift now applied per collection); Copernicus GLO-30 is displaced (-1.19 E, -0.31 N) m and 0.97 m high against the fused lidar (recorded, applied by `tile.sources.Shifted`, not yet blended into the lidar pyramid). The fused build passes the contract checks (0.5 step consistency, 0 border mismatches in 4.26 M) and rebuilds bit-identically. Tests: `pipeline/tests/test_fuse.py` (25 pipeline tests pass).

Not done: blending GLO-30 into the lidar across levels (18 vs 23); an absolute anchor better than "newest collection"; tiles other than x43y450.
