---
id: terrain-0024
layer: terrain
title: "vv014 lower band too dark and olive: split albedo vs lighting"
status: claimed
owner: claude-agent-colour2
branch: terrain/0024-vv014-lower-band-split
claimed_at: 2026-12-11
depends: [terrain-0022]
metric: vv014 lower band radiance ratio to lit terrain (r/g/b), ours 0.75/0.84/0.85 vs photo 0.85/0.90/0.86
---

## Goal

forest1 (trees-conifer-0019) measured the vv014 lower vegetated band, with no forest drawn, against lit terrain in the same frame. In radiance at fixed exposure it reads 0.75/0.84/0.85, against the photo's 0.85/0.90/0.86: darker and more olive than the photo's bright yellow-green maple and oak. Find out how much of that gap is albedo and how much is lighting, with numbers, before changing anything.

## Work

- Albedo: compare June HLS with MODIS for those cells; check the communities that terrain-0022 left uncorrected (oak, mesic conifer, shaded aspects); compare mid-June phenology with the photo date, 2008-06-11.
- Lighting: sky visibility, bounce light, the sun at 21 deg.
- Tool: `layers/trees-conifer/tools/canopy_band.py` (branch trees-conifer/0019-rock-stand).

## Acceptance

- The split is reported to the lead with numbers. No fix lands before the lead has seen it.
