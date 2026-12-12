---
id: flowers-0002
layer: flowers
title: Forbs and wildflowers of the Salt Lake benches in the live engine (near instanced, far aggregated)
status: claimed
owner: claude-agent-herb1
branch: grass/0004-herb-patchiness
claimed_at: 2026-12-12
depends: [grass-0004]
metric: herb/flower_pixel_share and colour classes vs dated bench photos; cell mean across the hand-off
---

## Goal

New `flowers` crate: forb species of the valley floor, benches and Wasatch meadows (arrowleaf balsamroot, mule's ears, silvery lupine, globemallow, sunflower, others from USDA PLANTS and NRCS ESDs) with heights, cover, leaf and flower colours and bloom windows by date. Near: explicit plants (leaves, stems, flower heads); far: aggregated colour that keeps the cell mean (rule 4), no flat colours (rule 9). Also writes the layer spec (`layers/flowers/README.md`, flowers-0001 content).

## Acceptance criteria

- Species table with sources; bloom by day of year from the world clock (ADR 0039).
- Distance sweep proves the hand-off: mean colour of a ground band within noise across the explicit to aggregate transition.
- Frame budget slice proposed in the README, cost measured on the L40S at the owner view.
- Gallery: photo / before / after crops.
