---
id: spikes-s4
layer: spikes
title: "S4: one global tile and one Salt Lake Valley lidar tile, end to end"
status: review
owner: claude-agent-s4
branch: worktree-agent-aa9876afce4b7e410
claimed_at: 2026-12-10
depends: []
metric: vertical/horizontal agreement between datasets (m); disk cost per km^2
---

## Question

Can we fetch one Copernicus GLO-30 tile and one high-resolution Utah lidar DEM tile covering part of the Salt Lake Valley, transform both into WGS84 ellipsoidal heights, and confirm they agree where they overlap?

## Acceptance

- Data under `$STW_DATA` (default `/data/stw/`), under 5 GB total.
- Measured offset between the datasets after correct datum handling, and how big it is without it.
- Disk cost per km^2 at each resolution, extrapolated to the whole valley and the planet.
- A hillshade image of each for visual check, findings in the journal. Code stays in `spikes/s4-earth-data/`.
