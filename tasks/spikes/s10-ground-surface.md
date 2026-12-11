---
id: spikes-s10
layer: spikes
title: "S10: natural ground from measured soil data (soil, gravel, rocks, litter) from 10 m to 1 mm"
status: review
owner: claude-agent-s10
branch: worktree-agent-a0bdd43300ba550df
claimed_at: 2026-12-10
depends: [terrain-0007]
metric: ground/realism_score (defined in this task) and GPU ms p99 along a 10 m to 1 mm descent
---

## Question

Bare ground is most of what you see near the camera in the Wasatch foothills: soil, gravel, cobbles, boulders, crust, leaf and needle litter. Can it be generated with no textures, driven by measured soil properties (texture class, rock fragment percentage and size classes, organic matter, from SSURGO/gSSURGO or SoilGrids), consistent with the measured terrain roughness spectrum (docs/research/05), and continuous from 10 m down to 1 mm within budget?

## Acceptance

- Physically grounded generation: grain-size distributions (e.g. Fuller or measured sieve curves) for rock fragments placed as stable integer-keyed objects; fine soil as a displaced and shaded surface whose roughness spectrum matches research 05 above 1 m and extends plausibly below it; at least one innovative representation choice justified against alternatives (e.g. analytic aggregate BRDF for sub-pixel gravel instead of geometry, SDF rocks, or LEADR/prefiltered displacement).
- Consistency across scale: the aggregate albedo and roughness of the pebbles at fine scale equal the coarse shading at far scale (S7-style metric).
- Define `ground/realism_score` with evaluation-only reference photos in `bench/references/heldout/ground/` (gitignored, licence manifest), spectrum and histogram statistics, and a perceptual metric; climb with experiments logged.
- GPU timing under exclusive gpu-lock with clock verification; contact sheet and local video in the gallery.
