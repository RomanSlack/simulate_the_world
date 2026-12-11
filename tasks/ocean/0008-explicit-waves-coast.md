---
id: ocean-0008
layer: ocean
title: "Explicit ocean waves at B2-B3: swell and wind sea from ERA5, TMA shoaling, whitecaps from the Jacobian"
status: deferred
owner:
branch:
claimed_at:
depends: [water-lakes-0005, ocean-0005]
metric: ocean.lod_radiance_delta
---

## Goal

Extend the shared FFT cascades (built for lakes in water-lakes-0005) to the ocean: two-component spectrum (wind sea plus swell from the ERA5 wave fields), Hasselmann directional spreading, TMA depth limitation from GEBCO, foam from the surface Jacobian with coverage held to Monahan (Dupuy and Bruneton 2012), and the slope-budget handoff to the BRDF.

## Why deferred

The Dive never brings the camera within about 900 km of a coast below 200 km altitude, so explicit ocean waves are never resolved on any golden path (ocean spec, Decision 1). Reopen after The Dive reaches M2, or when a coastal bench path is added.

## Acceptance criteria (when reopened)

- `ocean.lod_radiance_delta` <= 3% mean on `bench/scenes/water/lod-pair-ocean`.
- Generated significant height and peak period within 10% of the ERA5 inputs; `water.mss_vs_coxmunk` within 5% with no negative BRDF residual.
- Within `pass.water`. No em-dashes.
