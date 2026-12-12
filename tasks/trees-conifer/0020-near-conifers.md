---
id: trees-conifer-0020
layer: trees-conifer
title: Near conifers inside 1 km through the trees instancing pipeline, a minimal archetype (minimal 0004)
status: review
owner: claude-agent-forest1
branch: trees-conifer/0020-near-conifers
claimed_at: 2026-12-11
depends: [trees-conifer-0018, trees-broadleaf-0001]
metric: close view conifer silhouettes vs sky; vv014 unchanged at 6 km; trees GPU ms at the close view
---

## Goal

Real conifers near the eye. Up close the stand fades out between 600 and 1,000 m, and nothing draws conifers closer, so a walk up Olympus's west face shows none (gallery 1034). Reuse trees-broadleaf's near instancing pipeline (placement, archetype meshes, LOD, `vis.depth`, `trees_broadleaf.surface`). Add one procedural conifer archetype: a trunk, whorled drooping branch tiers and needle-cluster cards. Proportions per species (Douglas fir, white fir, subalpine fir, Engelmann spruce), with a seeded variety of height, lean and missing branches. Positions, radii and heights come from the stand's crown lattice inside 1 km. The stand keeps the gap ground there and fades its crowns out where the instances take over, so the mean holds (rule 4).

This is a minimal 0004 (one archetype per species, procedural, no grown library). 0004 keeps the grown library@1 and base generator; 0005 keeps the GPU LOD chain beyond the trees pipeline's three mesh LODs.

## Acceptance

- Close view (west face, 40.656 N 111.792 W, looking east and up): real conifer silhouettes against the sky (gallery engine | crops).
- vv014 at 6 km unchanged within noise (forest-pixel mean and shade fraction).
- GPU cost at the close view within the trees budget (2.0 ms, Valley View profile), measured under the exclusive lock.
- Deterministic placement (integer hashing on the stand lattice); rule 9 (no flat facets: bark and needle detail).
- Contract change for trees-broadleaf agreed with the lead and broadleaf1 before code in their layer.

## Review notes (2026-12-12, forest1)

- Rebased on main (8f7cae4) on its own: no 0019/0021/0024 commits. Near conifers draw with `--trees --forest` (on in `--stand`). Clippy and layer tests pass.
- Close view: trees 1.64 ms p50 (broadleaf 1.17 + stand 0.48, L40S, exclusive). p99 is not clean yet: spikes did not reproduce between twin runs.
- Handover existence mismatch 74% -> 1.2% (CPU cell table); instance brightness calibrated on front-lit and backlit views; walk tflick 3.632 vs 3.654.
- After the rebase: orbit_shots_check passes; vv014 band L* 42.86 (`--forest`) vs 43.15 (no flag; `--stand` already turns the forest on). Not re-measured against main: the far path (beyond 1.5 km) is unchanged since 1f224e1, which measured vv014 means unchanged.
- Open, not blocking: ground litter, the popping walk at 800 to 1000 m, and a clean p99.
