---
id: clouds-0007
layer: clouds
title: "Cloud shadows and cloudy sky: shadow map, sun-transmittance query, sky view and SH9"
status: open
owner:
branch:
claimed_at:
depends: [clouds-0005, atmosphere-0007]
metric: clouds.ground_irradiance_err
---

## Goal

Publish the outputs other layers light with:
- `clouds.shadow_map`: two sun-space cascades, as a beer shadow map;
- the shader query `cloud_sun_transmittance`: reads the cascades inside their range and the column optical depth beyond it, so cloud shadows exist from orbit;
- `clouds.sky_view` and `clouds.sky_sh9`.

## Context

See the spec's Outputs section. Consumers are `lighting-gi`, `water-lakes` and `ocean`. Background: Hillaire 2016 section 5.9 and UE's beer shadow maps.

## Acceptance criteria

- **Shadow accuracy:** `cloud_sun_transmittance` vs the CPU reference at 10^5 random ground points: absolute error <= 0.02 inside cascade range and <= 0.05 beyond.
- **Ground irradiance:** `clouds.ground_irradiance_err` <= 10% vs the Mitsuba ground-irradiance map from clouds-0003. If 0003 has not landed, compare against a CPU Monte Carlo slab instead and state which reference was used.
- **No seams:** no visible seam at the cascade boundary or at the cascade-to-column handoff. Check by sweeping the shadow edge across each boundary; FLIP must stay below noise.
- **Budget:** `clouds.shadow` <= 0.10 ms and `clouds.sky` <= 0.05 ms p99, measured through `tools/gpu-lock`.
- No em-dashes.
