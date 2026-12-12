---
id: trees-broadleaf-0003
layer: trees-broadleaf
title: "Leaf-off in winter from the world date (ADR 0039), bare branches with snow on top"
status: claimed
owner: claude-agent-snow2
branch: snow-ice/0003-stand-reads-snow
claimed_at: 2026-12-12
depends: [snow-ice-0002]
metric: visual (gallery) and bench/snow dark_share / L_median on the valley band at the owner pose, 2013-02-01
---

## Goal

The explicit valley broadleaf trees (cottonwoods, box elder, willow, Gambel oak) draw full green leaves in February. Deciduous trees are leaf-off from about mid-October to May. Drive leaf presence from the world date (ADR 0039 decision 2: one clock, no private season switch). In leaf-off, draw the trunk and branch tubes only, with snow lying on the upward faces of the branches when `snow_ice.ground` reports interception (ADR 0038).

## Context

- Lead, 2026-12-12: gallery 1458 shows green summer crowns in the February snow scene. No broadleaf agent is active, so snow-ice takes this task.
- ADR 0038 point 4 puts the date in the snow contract. The stand's own broadleaf communities (oak and maple thickets) are a separate change on the stand side.
- Leaf phenology for the Wasatch front: Gambel oak leaf-out early to mid May, leaf fall October. Cottonwood leaf-out April, leaf fall late October (USDA FEIS species pages). A first cut is a hard window with a hashed per-tree offset of about 2 weeks. Senescence colours are later work.

## Acceptance

- At 2013-02-01 the owner view shows no leaves on explicit broadleaf trees. At 2012-06-25 the frame is unchanged within run-to-run noise (bench/snow/merge_check.sh method).
- Branches carry snow on top in the snow scene. Gallery still with caption.
- trees_broadleaf GPU time does not rise (leaf cards skipped, not just hidden).
