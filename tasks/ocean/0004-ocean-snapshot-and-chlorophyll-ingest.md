---
id: ocean-0004
layer: ocean
title: "Ingest the ERA5 ocean snapshot (wind, sea ice, waves) for the clouds' day and the monthly chlorophyll climatology"
status: open
owner:
branch:
claimed_at:
depends: [ocean-0001, clouds-0004, data-pipeline-0002]
metric: ocean.ice_area_err
---

## Goal

Write `stw.ocean.snapshot/1` (ocean spec, Inputs) for the same ERA5 date and hour as the clouds default day, and chlorophyll pages (month of year) from the ESA OC-CCI (or NASA OBPG MODIS-Aqua) 1998 to 2020 monthly climatology.

## Acceptance criteria

- STAC catalog items with licence (ERA5 CC BY 4.0; OC-CCI licence confirmed from the provider and recorded, otherwise use OBPG), checksums and attribution strings.
- Snapshot file in the spec's format at 0.25 deg; wave fields regridded from 0.5 deg; the header shares the clouds snapshot id. Every downloaded file written to disk as it arrives and skipped on rerun (AGENTS.md).
- Chlorophyll pages: log10 mg/m^3 as u8 at about 4 km, land and ice masked; pyramid rule (area-weighted mean in log or linear space) documented and tested.
- `ocean.ice_area_err`: ice area as rendered (concentration x cell area) vs the raw ERA5 `siconc` integral <= 1%; report the difference vs NSIDC G02135 daily extent for the date (for scale, the 1991 to 2020 June medians are Arctic 11.34 and Antarctic 13.34 million km^2).
- Disk within the ocean budget (1.5 GB). No em-dashes.
