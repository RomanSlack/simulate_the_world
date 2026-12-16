---
id: grass-0004
layer: grass
title: Patchy herb layer: bunch clumps with bare gaps, species mixture, cured vs green by date
status: claimed
owner: claude-agent-herb1
branch: grass/0004-herb-patchiness
claimed_at: 2026-12-12
depends: [grass-0002]
metric: herb/ground_band_stats vs late-June bench photos (bare share, colour variety, patch-size slope)
---

## Goal

Owner request 2026-12-12: the owner view (`tools/valley-view-live`, 2012-06-25 21:00 UTC) shows one uniform tan grass carpet. Real late-June valley and bench vegetation is a patchy mix: cheatgrass (cured by June), bluebunch wheatgrass and other bunchgrasses, bare soil and biological crust between clumps. Make the grass layer patchy and mixed, with cured vs green set by the date from the world clock (ADR 0039).

## Acceptance criteria

- A photo vs render statistic of the near and mid ground (bare share, colour variety, patch-size distribution) against open-licence late-June photos of Salt Lake benches and foothills (manifest with licences, images outside git), before and after.
- Bare share and colour variety move toward the photos; patch-size slope within the photo range or the gap explained.
- Cured share per species is a function of the date (sourced phenology), not a constant.
- Canopy (far field) keeps the blades' mean at the handoff (distance sweep), rule 4.
- grass GPU cost on the L40S stated before and after; no more than +0.3 ms at the owner view.
- Gallery: photo / before / after crops at eye height, 100 m and 1 km.
