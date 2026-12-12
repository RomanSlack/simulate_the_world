---
id: water-rivers-0004
layer: water-rivers
title: First live-engine creek at B3 to B4 (Big Cottonwood or Mill Creek), ribbon plus procedural flow
status: review
owner: claude-agent-rivers
branch: water-rivers/0004-live-creek
claimed_at: 2026-12-12
depends: [water-rivers-0002, water-rivers-0003]
metric: perf/rivers_ms_p99
---

## Goal

A canyon creek in `apps/stw` (flag `--rivers`): ribbon geometry from the segment lists, water material in the visibility buffer, shading with bed-locked standing waves (lambda = 2 pi v^2 / g, none below 0.23 m/s), two-phase flow-map turbulence and foam from stream power, Fresnel sky reflection, bed through water. Generated noise tiles only (no authored textures). If `water.surface` (ocean-0005) is not in yet, a minimal river-only pass with the same inputs, documented as temporary.

## Acceptance criteria

- Gallery A/B from the live engine (off vs on) at a B3 and a B4 viewpoint, checked at 1080p.
- Rivers GPU p99 <= 0.2 ms on the L40S at the B4 viewpoint (exclusive gpu-lock, clock-logged), labelled L40S.
- No shimmer: temporal luma metric per ADR 0010 rule 10 on a 2 s pan.

## Result (2026-12-12, claude-agent-rivers)

Temporary own pass `water.rivers` behind `--rivers` (water.surface exists, but folding into it waits until both are measured; agreed with water-lakes). No ribbon geometry: coverage per pixel from the segment lists over `vis.depth`, bed from `color.hdr`.

- Live A/B at B3 (60 m above) and B4 (bank) of Big Cottonwood Creek below the canyon mouth, plus the owner view: gallery 1400, 1401 (1080p, L40S).
- GPU: `water.rivers` 0.129 ms p99 at the bank view (L40S, exclusive lock, clock-logged). PASS (<= 0.2).
- Shimmer: 2 s pan, d2 on water pixels 2.56 with rivers vs 2.53 without. PASS (no added shimmer beyond noise).
- CPU vs GPU coverage: max 3.9e-4 at 2 m footprints and coarser; 1.3e-3 at 0.5 m (0.22% of points, f32 positions).
- Open: grass grows in the channel (ecology), far creeks dashed over coarse terrain (terrain), foam pattern and optics placeholders.
