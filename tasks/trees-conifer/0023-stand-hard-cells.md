---
id: trees-conifer-0023
layer: trees-conifer
title: Stand draws blocky cover cells on the valley floor (city albedo read as woody cover; hard community cell edges)
status: review
owner: claude-agent-forest1
branch: trees-conifer/0023-stand-hard-cells
claimed_at: 2026-12-12
depends: [trees-conifer-0018]
metric: owner view valley floor, pixels differing from --no-forest by >5%; vv014 forest/no-forest means unchanged
---

## Goal

Bug from terrain via the lead: brown and green blocky rectangles across the owner view's right mid-ground come from the stand. They go away with `--no-forest` and stay with `--no-albedo`.

## Cause

- The valley floor's communities are Natural Present BpS classes (ecology field v2: Montane Sagebrush Steppe, Greasewood Flat, Montane Riparian). None of them is a developed class.
- All June-table communities unmixed cover per pixel, against the open matrix. So pixels darker than the matrix (the city's roofs, asphalt and lawns in the June albedo) became woody cover, even in communities whose June median cover is 0.
- The stand read community cells (level 18 to 20, 30 to 40 m) as stored words without blending, so the cover changed at hard cell edges.

## Fix

- Per-pixel unmixing only where the community is wooded by its own June median cover (above 0), or is a thicket form (`per_pixel_community`). Open communities keep their table cover (0).
- The community word is blended bilinearly between the four nearest cell centres at the footprint's level (`state_filtered`, with a CPU twin and test).

## Acceptance

- Owner view: no blocky cells. Valley floor (right mid-ground) within 5% of `--no-forest` on at least 95% of pixels. Measured: 99.1% (68.6% before).
- vv014 at the solved pose: forest/no-forest means unchanged. Lower band 0.908/0.894/0.95 vs 0.908/0.895/0.95; whole frame equal; shade 34.5% vs 34.4%.
- Gallery 2026-12-12/1002.
