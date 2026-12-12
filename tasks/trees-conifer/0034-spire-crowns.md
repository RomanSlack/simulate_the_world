---
id: trees-conifer-0034
layer: trees-conifer
title: Distant conifers read as spires, not spheres (explicit crown appearance)
status: claimed
owner: claude-agent-spire1
branch: trees-conifer/0034-spire-crowns
claimed_at: 2026-12-12
depends: [trees-conifer-0015]
metric: valley/vv014_crown_aspect (new), stand ms
---

## Goal

Owner (2026-12-12): "the trees on the mountain all look like spheres". From 600 m out the
stand pass draws explicit crowns as view ellipses with sphere shading. Real Wasatch conifers
at 0.5 to 10 km read as narrow dark spires: pointed tops, width / height 0.25 to 0.45, a lit
flank and a shaded flank with a hard terminator, dark gaps, long pointed cast shadows at low sun.

## Scope (agreed with forest1 through the lead, 2026-12-12)

Mine: crown geometry in crown_test (the ellipse test, rho / rv, offsets, tint), the crown-pixel
shading block, crown_radii, rv / tvv / av setup, new profile or impostor code. Not mine: the
existence line, member_threshold, drawn_share, lattice_m, the ground-pixel branch, the class 1
composite, clumps. Shared contract: CrownHit (hit, o, tint) and rv (drawn_share). A changed hit
area must keep drawn_share valid (rule 4), or be agreed first.

## Acceptance

- Offline evaluation reference (brute-force render of growth archetypes in a stand patch at
  1, 3, 8 km), labelled as such; each candidate measured against it: silhouette aspect, top
  pointedness, sunlit/shade split, crown-gap contrast, cast-shadow length.
- The kept candidate live in apps/stw: vv014, owner view, a golden-hour scene, before / after.
- Rule 4 test holds; no pan shimmer beyond the current tflick; stand ms within its budget (L40S).

Renumbered from 0032 (collision with forest1's class1-anchor) on 2026-12-12.
