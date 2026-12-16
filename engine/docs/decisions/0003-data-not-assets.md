# ADR 0003: Measured data yes, authored assets no

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** all layers, `pipeline/`, `bench/`

## Context

The project forbids hand-made content (models, textures, sounds) so that everything is generated and scales to the whole planet. But a faithful Salt Lake Valley needs real elevation, geology, soils, climate, and vegetation history. Research: [../research/03-earth-data-salt-lake-valley.md](../research/03-earth-data-salt-lake-valley.md).

## Decision

- **Allowed as runtime inputs:** measured observations of Earth and of the sky seen from it (star catalogs, solar spectra, lunar topography and albedo, planetary ephemerides; amended 2026-12-10 for the `celestial` layer), ingested through `pipeline/` (elevation, bathymetry, geology, soils, hydrology, climate, vegetation classification maps, spectral reflectance tables from the literature).
- **Allowed for evaluation only:** photographs and satellite imagery, under `bench/references/`. The engine never reads them.
- **Forbidden:** 3D models, image textures, HDRIs, sound samples, scanned assets, anything authored in another tool.
- **Licensing:** the default build profile `open` uses only public domain, CC0, and CC BY sources. Non-commercial or share-alike sources (FABDEM, WorldClim, OpenStreetMap-derived masks) are restricted to a `research` profile. Attribution is generated from the data catalog.
- Data lives in `$STW_DATA` (default `/data/stw/`), never in git.

## Alternatives considered

| Option | Why not |
|---|---|
| Fully procedural Earth (no data) | Cannot be the real Salt Lake Valley |
| Satellite imagery as terrain texture | Bakes in humans, shadows, and season; caps detail at the image resolution; violates "code is the only authoring tool" |
| Photogrammetry scans | Authored assets by another name |

## Consequences

- Every surface detail below about 0.5 m must come from procedural models grounded in science.
- The bench needs reference photo sets with location and time metadata.

## How we would know we were wrong

A layer cannot reach M4 without some measured input that this policy forbids. Then extend the allowed-data list via a new ADR, never by importing assets.
