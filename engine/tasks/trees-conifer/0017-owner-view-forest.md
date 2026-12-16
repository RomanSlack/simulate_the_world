---
id: trees-conifer-0017
layer: trees-conifer
title: "Forest at the owner view: rule 4 at the current view, aspect-driven stands, crown transmission"
status: review
owner: claude-agent-forest1
branch: trees-conifer/0017-owner-view-forest
claimed_at: 2026-12-11
depends: [trees-conifer-0016]
metric: owner-view mountain band linear mean with --forest over without (fixed exposure), target 1.00 +- aspect
---

## Goal

The lead kept `--forest` off in `--stand` after gallery/live/1092: at the owner view (40.701214,-111.858794,156,2, 2012-06-25T21:00Z) the Wasatch front went dark slate-blue with a camouflage pattern. Check rule 4 there, fix what breaks it, and make the pattern follow aspect.

## Acceptance

- Band mean with and without `--forest` at one fixed exposure (`--exif 8,0.004,100`, `tools/owner_rule4.sh` + `tools/band_mean.py`): equal when the terrain terms are off; the remaining difference explained.
- Mean-preservation tests in `stand/tests/model.rs` at every geometry, not only the reference.
- Before/after in the gallery with the band means.

## Result (2026-12-11, L40S)

- Cause 1: the stand's mean followed its own BRDF (crowns seen at grazing angles from 10 km are dark), so it fell below the bare terrain, which has none. Fix: a view-mean factor on ground and crowns makes the clump-pattern mean equal albedo x Lambert at the current light and view (`view_mean_factor`, bounds 0.25..4).
- Cause 2: the insolation term counted steepness (cos slope - 1 < 0 on every steep slope), so stands thickened on all mountains. Fix: aspect part only, tan(lat) n.south, zero mean over aspects (`aspect_insolation`).
- Forest pixels' linear mean, with over without, r/g/b: 0.62/0.74/0.85 before, 0.82/0.89/0.94 after; mountain band 0.875/0.907/0.948 before, 0.94/0.96/0.98 after.
- Isolation: membership = area mean (debug 9) gives 0.995; insolation weight 0 gives 1.00; weight -1.5 gives +5%, +1.5 gives -5%. So the remaining darkening is aspect: from this standpoint the visible faces are the north-west ones.
- Crown transmission (single forward scattering, 0.0035/0.019/0.0002): below noise in both test views (vv014 L -0.3). Kept: it is physical and cheap, and it matters in backlit views.
