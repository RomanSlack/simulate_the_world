---
id: materials-0003
layer: materials
title: BRDF library v1 (rough diffuse with opposition lobe, dielectric specular) with a white-furnace test
status: open
owner:
branch:
claimed_at:
depends: [materials-0001]
metric: materials/white_furnace
---

## Goal

Replace the app's Lambert stand-in with the layer's first BRDFs: a rough diffuse model for rock and soil (Oren-Nayar or a Hapke-style form with a shadow-hiding opposition lobe, Hapke 1986) and a GGX dielectric specular with F0 0.04, driven by `materials.albedo.a` (roughness).

## Acceptance

- `materials/white_furnace`: albedo 1, uniform unit radiance, 64 x 64 view directions: reflected energy 1.00 within 1% and never above 1, for every BRDF and roughness in its range (CPU test, plus a GPU parity test).
- Mean display luma on `dive-orbit-to-summit` frames 3400 to 5100 changes by under 2 levels against Lambert at the 28 degree default sun (the measured albedo is a hemispherical mean; a larger change needs an explanation).
- Cost of the resolve change reported (`app.surface_resolve` p99).
