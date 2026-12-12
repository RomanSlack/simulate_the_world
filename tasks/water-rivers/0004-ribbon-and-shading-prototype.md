---
id: water-rivers-0004
layer: water-rivers
title: First live-engine creek at B3 to B4 (Big Cottonwood or Mill Creek), ribbon plus procedural flow
status: claimed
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
