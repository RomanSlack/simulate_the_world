---
id: clouds-0023
layer: clouds
title: Cloud dynamics from the world clock (hourly interpolation, continuous advection, cumulus life cycles)
status: claimed
owner: claude-agent-clouds15
branch: clouds/0023-dynamics
claimed_at: 2026-12-12
depends: [clouds-0016]
metric: time-lapse at 60x without hour beats or pulsing; cover vs ERA5 hourly within the clouds-0012 tolerance; cloud motion vs ERA5 wind within 20%; march + bake +0.1 ms p99 at most
---

## Goal

The clouds follow the world clock: they drift with the ERA5 wind and form, grow and dissipate, with no snap on the hour. The cloud state comes from the world instant (ADR 0020, ADR 0039). Today one snapshot is picked at startup, and advection uses app time. Design: ADR 0042 (Proposed).

## Steps

1. The app passes the world instant. Snapshot pair A/B chosen from it, with the blend weight `w`.
2. Two column sets in `CloudField`, blended in `cl_column` (CPU `density.rs` mirrored).
3. Advection integral from 00 UTC (per-column `D_a`, closed form inside the hour).
4. Hour crossing without a reset: B becomes A, and the next hour loads in the background.
5. Per-cell life cycles, mean-preserving; measure cover vs ERA5.
6. Clipmap re-bake by age; the shadow map follows.
7. Hourly `-blcu` variants for 2012-06-25.
8. Time-lapse (live engine) to the gallery: owner view, 18 to 03 UTC at 60x.

## Acceptance

- Same `--utc` gives the same image (determinism). Hour crossings are invisible: frame difference at the crossing within the run's frame-to-frame noise.
- Cover per hour within the clouds-0012 tolerance of ERA5.
- Motion vs ERA5 cloud-level wind within 20% speed and 20 deg direction.
- Cost +0.1 ms p99 at most at the owner view (L40S).
