---
id: shrubs-0005
layer: shrubs
title: Gambel oak, maple and mahogany canopy spectra from NEON REDB
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0013, shrubs-0002]
metric: shrubs/canopy_brf_err
---

## Goal

Replace the stand-in tones (oak bush canopy *Q. douglasii*, *C. montanus* branch) with canopy reflectance extracted from NEON AOP over Red Butte Canyon (data-pipeline-0013), per species, converted to leaf optics through S14's L0 to canopy relation so the L2 and L3 levels reproduce the measured canopy.

## Acceptance criteria

- L2 canopy BRF at the flight geometry within 10% of the REDB per-species median in B2, B3, B4 and B8.
- Sources and licences recorded in the README.
