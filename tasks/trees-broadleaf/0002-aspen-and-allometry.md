---
id: trees-broadleaf-0002
layer: trees-broadleaf
title: Quaking aspen near the eye; base flare and Fremont range fixes
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0020]
metric: eye-height A/B vs photos; trees budget 2.0 ms
---

## Goal
1. Quaking aspen (Populus tremuloides) drawn as instanced trees near the eye in aspen and aspen-mixed-conifer communities. Today no layer draws aspen stems: broadleaf skips those communities and the near conifers cover only mixed-conifer and spruce-fir. Beyond 600 m the conifer stand draws them statistically, so near and far must hand over the same way as ADR 0026 (exact crown cells, complementary split).
2. Base flare: `grow.rs:232` sets the stem base radius to 1.6 x the DBH radius, so stems read about 1 m across at the foot. Use a measured flare (taper equations, e.g. Kozak) per species.
3. Fremont cottonwood should not appear in montane riparian; keep it to low valley-floor riparian (elevation and community rule from the ecology field).

## Acceptance
- Aspen: white-to-greenish bark (measured spectra) with black branch scars and eye spots as procedural relief (rule 9), DBH 20 to 40 cm, heights 10 to 20 m, clonal clumping, published crown allometry. Eye-height A/B in an aspen stand.
- Stem foot within 1.2 x DBH for cottonwoods unless the taper data says otherwise.
- Trees budget held (2.0 ms at a close in-stand view, L40S then 4070).

## Notes
Found by forest1 (trees-conifer-0020), 2026-12-12.
