---
id: atmosphere-0005
layer: atmosphere
title: "Aerial-perspective froxel volume and composite"
status: claimed
owner: claude-agent-sky4
branch: atmosphere/0007-0005-irradiance-aerial
claimed_at: 2026-12-11
depends: [atmosphere-0004]
metric: pass.atmosphere
---

## Goal

Implement the 32x32x32 froxel volume (slices to 128 km), per-pixel ray march beyond it, and aerial perspective applied in `atmosphere.composite`.

## Context

Spec representation table (B1 to B3) and budget (0.5 ms line, target 0.4 ms).

## Acceptance criteria

- `pass.atmosphere` GPU ms p99 <= 0.5 ms on `dive-orbit-to-valley` and `stress-1000mph-100m`.
- Horizontal transmittance at 20 km within 1% of the CPU integrator; froxel and ray march agree at the 128 km seam within 1%.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
