---
id: spikes-s13b
layer: spikes
title: S13b meadow cost and invisible handoff
status: claimed
owner: claude-agent-meadow2
branch: spikes/s13b-meadow
claimed_at: 2026-12-11
depends: [spikes-s13]
metric: grass/gpu_ms_p99
---

## Goal

S13 (spikes/s13-meadow-*) works at E1 (0.76 ms, 10 to 2 km, luminance within 2.5% of brute force) but blade bands cost 3.3 to 8.1 ms p99 camera and 15.5 ms eye (2.0 ms grass budget), and the E0 to E1 handoff is 6 levels (gate 0.5). Most of the cost is rasterizing millions of sub-pixel blade strips.

## Try, measuring each as its own experiment

1. Compute rasterization or stochastic coverage splats for sub-pixel blades (S1b: compute raster 0.72 vs 0.93 ms at 2 px).
2. Move E1 closer (E1 below 300 m) once E1 gains per-pixel texture (structure tables already ray-cast from blades).
3. Handoff blend designed against ADR 0010 gates (0.5 levels per handoff, 2 cumulative).

## Acceptance

- Each band at most 2.0 ms p99 at 1080p, exclusive lock, clocks verified.
- Handoff at most 0.5 levels; popping under 2 levels in at least 98% of pixels.
- Luminance vs brute force within 3% mean at 1080p references.

## Status (2026-12-11, paused by the lead: machine overloaded)

Paused with WIP committed on `spikes/s13b-meadow`. Results so far in `spikes/s13b-meadow/README.md` and `experiments.jsonl` (s13b-001 to s13b-034): camera p99 per band 0.76 / 1.50 / 2.88 / 4.83 / 4.93 / 2.56 ms (from 0.77 / 3.30 / 6.96 / 8.25 / 7.43 / 3.10); handoff -4.7 to -7.4 levels at 1080p (E1 dark at grazing view); popping 11.7 to 16.8%; whole-meadow luminance within 3% at 50 m and 5 m.

**Next step on resume:** the 0.5 m 1080p reference is done (S13: +2.76%); run `engcfg.sh /data/stw/out/s13b/r1080 0.5 c71w2 "--opt 71 --wmin 2"`, then `S13_OUT=/data/stw/out/s13b/r1080-c71w2 python3 analyze.py ladder` and add the 0.5 m row for the best configuration to the README, add the 0.5 m numbers to the journal section, set status to `review`.

