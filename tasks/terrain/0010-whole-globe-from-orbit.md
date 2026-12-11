---
id: terrain-0010
layer: terrain
title: Draw the whole globe from orbit (GPU selection drops nodes beyond face anchor reach)
status: claimed
owner: claude-agent-terrain4
branch: terrain/0010-whole-globe-from-orbit
claimed_at: 2026-12-11
depends: [terrain-0003, terrain-0004]
metric: terrain/crack_px_max on both Dive paths above 7,000 km (522 px today)
---

## Goal

From orbit the live app draws only a shield-shaped patch of the planet (one cube face region around the anchor) and the rest of the globe is missing (gallery 834; live app frame 0 of dive-orbit-to-valley-wgs84). terrain-0004 traced it to the GPU selection dropping nodes beyond the face anchors' reach (terrain-0003 / core-coords-0004). Fix it so the whole visible hemisphere is drawn at every altitude, within the terrain budget.

## Acceptance

- Live app headless shots at frames 0, 600, 1200 of dive-orbit-to-valley-wgs84 show the full disc of the Earth (no missing faces), checked by a coverage test: every pixel whose view ray hits the WGS84 ellipsoid is terrain.
- crack_px_max 0 on both Dive paths above 7,000 km (terrain-crack-bench).
- GPU and CPU selection still agree exactly; selection p99 within its budget.
- Do not edit apps/stw; integration notes in the README log.
