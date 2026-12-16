---
id: terrain-0009
layer: terrain
title: Publish height pages, page arrivals and a measured-height query for lighting-gi
status: open
owner:
branch:
claimed_at:
depends: [lighting-gi-0002]
metric: lighting/horizon_gen_ms_p99
---

## Goal

Give lighting-gi what horizon generation needs through terrain's published contract, instead of lighting-gi reading terrain internals (requests from lighting-gi-0002, listed under Inputs in layers/lighting-gi/README.md).

## Requests

1. Publish `terrain.height_pages` as a shared GPU resource (page pool plus page table), read-only for other layers.
2. Publish the list of pages that became resident each frame (keys and pool slots).
3. A residency policy that keeps enough nearby measured pages resident for horizon generation: about 9 x 9 pages per level around the camera (lighting-gi-0002 measured 5,041 data pages for the dive's 1,540 pages).
4. A CPU height query over measured data only (no procedural detail), for references and tests.

## Acceptance criteria

1. The four outputs are documented in the terrain README Outputs section and exposed in code.
2. lighting-gi's horizon generator reads only these outputs (terrain stays a dev-dependency or less).
3. No regression in terrain metrics (lidar RMSE, normal error) or terrain frame cost.
