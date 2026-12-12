---
id: water-lakes-0003
layer: water-lakes
title: "Water body, coverage and fetch pages for the Salt Lake region (Great Salt Lake, Utah Lake, Bear Lake, Twin Peaks tarns)"
status: claimed
owner: claude-agent-lakes
branch: water-lakes/0003-water-bodies-and-surface-pass
claimed_at: 2026-12-12
depends: [water-lakes-0002, data-pipeline-0004]
metric: lakes.coverage_consistency
---

## Goal

Write the `water_body`, `water_coverage`, `water_fetch` and `lakebed_class` page layers (`stw.hpage/1`) and the body table for the showcase region, so the renderer and `soil`/`ecology` can read lakes.

## Acceptance criteria

- Bodies: Great Salt Lake (topobathymetric bed), Utah Lake, Bear Lake, and the tarns within 5 km of Broads Fork Twin Peaks (Lake Blanche and neighbours; synthesized beds flagged in provenance). Report each tarn's distance and bearing from the summit (replaces the spec's UNVERIFIED "about 1 to 3 km").
- Coverage is connected-component aware (a depression below the level but not connected to the lake is not lake) and its pyramid is area-weighted.
- `lakes.coverage_consistency`: parent vs mean of children <= 1 u8 step on every page; total Great Salt Lake area at the coarsest level within 0.5% of the finest.
- Fetch in 16 directions at about 200 m for the large lakes (ray march to the shore over the coverage at the finest data level); fetch = body size for ponds.
- CPU `water_at`, `shore_signed_distance_m` and `fetch_m` implemented and unit-tested against the pages. No em-dashes.
