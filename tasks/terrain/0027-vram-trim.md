---
id: terrain-0027
layer: terrain
title: Trim overprovisioned terrain buffers to measured high-water marks (400 MB total)
status: open
owner:
branch:
claimed_at:
depends: [terrain-0026]
metric: terrain VRAM total (MB, by allocation)
---

## Goal

Terrain allocates about 474 MB (README, VRAM line, 2026-12-12). Several buffers are sized for worst cases nobody has measured. Bring the total to 400 MB or less, normal tiles included, without new holes, stalls or quality loss. Do not raise the tile count here.

## Context

Candidates (sizes by allocation):
- Generation jobs: 20.9 MB, `MAX_JOBS` 65,536 x 320 bytes. The per-frame generation cap is far lower, except the 4x lift when the ground near the eye is missing.
- Selection edits: 8.4 MB, `MAX_EDITS` 131,072 x 64 bytes.
- Page bounds: 21.0 MB, 16,384 page slots x 320 words. It could be built only for levels selection reads, or stored as u16 pairs.
- Also worth a look: the leaf list (4.2 MB, `LEAF_CAP` 262,144) and the readback ring (8 x 0.7 MB).

## Acceptance

- High-water marks of jobs per frame, edits per frame, leaves and page-bounds use, measured along the whole Dive and the Valley View profile (`--stand`, fast turns, the spin of terrain-0020). Record them in the README.
- Each cap is set from its high-water mark with stated headroom, and overflow is counted and handled. A full list must defer work to the next frame, never drop it silently.
- Terrain VRAM total at most 400 MB, recounted in the README.
- No regression:
  - whole_globe test;
  - terrain-crack-bench (cracks, uncovered, pops);
  - `terrain` p99 on the live dive (L40S, exclusive lock);
  - missing and near-missing counters through the spin.
- Determinism (added 2026-12-12 by the lead, from terrain-0028): frame content must not depend on readback timing beyond the fade window. Today it does: which clusters hold a normal tile while the pool is short depends on when read-backs land, so two identical vv014 runs differ in 3.7% of pixels (more than 4 codes). Trimmed caps must not make this worse, and the tile assignment must be fixed so that two identical runs of the vv014 still and the Dive stills match within the fade window. Repro: render the vv014 still twice (`out/l10/run.sh` in terrain-0028's notes) and diff.
- experiments.jsonl, README log, journal.
