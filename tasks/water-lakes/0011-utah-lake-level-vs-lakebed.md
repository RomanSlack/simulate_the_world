---
id: water-lakes-0011
layer: water-lakes
title: "Utah Lake level vs lakebed: flat green patches of bed above the water level"
status: open
owner:
branch:
claimed_at:
depends: []
metric: lakes.dry_bed_fraction
---

## Goal

No part of Utah Lake's open water should render as land. In eye-height views of northern Utah Lake, large flat green patches of the bed show through the water (gallery `2026-12-12/lakes-utah-green-patches.jpg`, live engine, L40S, eye 3 m at 40.30 N 111.83 W, statistical BRDF arm; the same patches appear with explicit waves on, so water-lakes-0005 did not cause them).

![Utah Lake green patches](../../gallery/2026-12-12/lakes-utah-green-patches.jpg)

## Context

- Utah Lake's level is the DEM-flattened water surface plus 0.15 m (README, "Water levels"; no natural level sourced). It has no measured bathymetry, so its bed is synthesized from shore distance and a maximum depth per body (README, "Depth").
- Likely causes, to check in this order: (1) the flattened DEM surface is not one height (lidar water returns vary by tens of cm across 380 km2, or tiles were flattened separately), so parts of the "bed" sit above level + 0.15 m; (2) the synthesized bed uses the DEM surface rather than level minus depth in places; (3) the wet mask (`wet_px` in `shaders/lakes.slang`) is too tight at small depths.
- Measured level to adopt: USGS gauge 10167000 (Utah Lake at Lindon) daily level, for the world's date or the June median; compiled bathymetry if one exists (Utah DEQ / BYU surveys).

## Acceptance criteria

- `lakes.dry_bed_fraction`: fraction of Utah Lake polygon texels where bed >= level, <= 0.1% (excluding mapped islands), measured on the region's pages.
- Before/after live renders of the view above in the gallery.
- Do not hide it by raising the level: level from a gauge, documented in the README with the source.
