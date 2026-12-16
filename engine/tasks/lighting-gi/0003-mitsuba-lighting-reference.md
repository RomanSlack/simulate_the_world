---
id: lighting-gi-0003
layer: lighting-gi
title: "Mitsuba 3 light-transport reference: exporter and the meadow-patch, cirque, forest-edge and gnomon scenes"
status: open
owner:
branch:
claimed_at:
depends: [atmosphere-0007, celestial-0004]
metric: lighting.irradiance_err (provides the reference)
---

## Goal

Build the truth reference that every lighting metric compares against (ARCHITECTURE.md section 6b). Export bench scenes from the engine's CPU generators to Mitsuba 3 and render path-traced references.

## Context

Spec Metrics section. Same approach as `clouds-0003`: never re-implement a generator in Python, and record the determinism hash of every export. Sun disc and sky radiance come from the `celestial` and `atmosphere` CPU functions. Until `atmosphere-0007` lands, use Bruneton's reference and record which source was used.

## Acceptance criteria

- Exporter `export_mitsuba(scene, t, out)`:
  - terrain clusters and plant geometry at a fixed `SimTime` (wind frozen);
  - materials as Lambertian albedo plus two-sided leaf transmission;
  - choose between `principledthin` (`diff_trans`) and a small Python BSDF, and justify the choice with a white-furnace test.
- Light: an 8192 x 4096 lat-long environment with the limb-darkened sun disc (about 12 px across). The disc integral equals direct normal irradiance within 0.5%.
- Scenes:
  - `meadow-patch` (sun 20 and 60 deg), `cirque` (with and without a snowfield), `forest-edge`, `gnomon`;
  - `path` integrator, max depth >= 64, 4,096 spp at 960 x 540;
  - a noise estimate per view from two seeds;
  - irradiance maps on receivers, split into sunlit and shadowed by a 256-sample `ray_test` visibility map.
- One `scalar_spectral` render of `meadow-patch`, to measure the RGB-vs-spectral error.
- Storage:
  - EXRs in `$STW_DATA/bench-refs/lighting/`;
  - manifest and checksums in `bench/refs/public/lighting/`;
  - render times recorded;
  - a gallery contact sheet.
- No em-dashes.
