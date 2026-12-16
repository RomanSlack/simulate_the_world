---
id: water-rivers-0006
layer: water-rivers
title: Late-June discharge and clarity v2 (snowmelt model, natural Jordan, 1991 to 2020)
status: open
owner:
branch:
claimed_at:
depends: [water-rivers-0001]
metric: rivers.q21_err
---

## Goal

v1's regression (area and mean basin elevation) misses by 41% median leave-one-out; the Jordan's natural 40 m^3/s is an estimate; canyon gauges stop by 1990. Build a degree-day snowmelt model on SNOTEL (Brighton, Snowbird, Mill-D) and climate normals, check the 1991 to 2020 shift, reconstruct Utah Lake's natural outflow, and fetch turbidity (Water Quality Portal) for clarity and IOP sets per stream.

## Acceptance criteria

- `rivers.q21_err` median <= 30% leave one gauge out.
- Natural Jordan June outflow with a sourced water balance and a stated range.
- An IOP set for "clear mountain stream" and "Jordan" with provenance.
