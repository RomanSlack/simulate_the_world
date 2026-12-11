---
id: trees-conifer-0006
layer: trees-conifer
title: Needle and bark surface lattices (B5) and the stomatal-band handoff to micro-plant (B6)
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [trees-conifer-0002]
metric: trees-conifer/needle_anatomy_err
---

## Goal

Implement `needle_surface` and `bark_surface` ([README](../../layers/trees-conifer/README.md), Outputs) for subalpine fir first: flat needle with midrib groove and notched tip, 3 to 5 stomatal rows each side of the midrib below and 3 to 6 above, stomatal apparatus 34 x 27 um (Lacourse et al. 2016), smooth grey bark with resin blisters on young stems. One integer lattice per organ read by both the shading and the relief path (S8 proposal).

## Acceptance criteria

- `needle_anatomy_err`: every measured needle and stomatal statistic inside its published range.
- Shading-to-relief handoff at about 40 mm invisible by the S8 metric (switch MAD below one frame of camera motion).
- Gallery: one needle at 1 m, 100 mm, 10 mm, 1 mm showing the stomatal rows.
- Find and record stomatal row spacing and density for subalpine fir from a primary source (currently UNVERIFIED).
- No em-dashes.
