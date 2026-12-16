---
id: clouds-0013
layer: clouds
title: Physical base light for thick cumulus (depth to top, liquid water thinning toward the base)
status: open
owner:
branch:
claimed_at:
depends: [clouds-0012]
metric: Valley View shaded/sky at fixed exposure (layers/clouds/tools/valley/dull.py; photos 2.57, now 1.61)
---

## Goal

Replace the Nubis vertical in-scatter probability (`CloudSettings::base_vprob`, a heuristic set to 0.5 in clouds-0012) with a physical model of the light diffused to cumulus bases and shadowed interiors, so the shaded parts approach the photos without losing the flat, distinct grey base or the cauliflower relief.

## Context

- clouds-0012 (gallery 935, experiments.jsonl "base multiple scattering"): at fixed exposure main had shaded/sky 1.31 against 2.57 in 52 photos. Lifting the base probability to 1 gave 1.95 but the base merged into the sides; base 0.5 gave 1.61 and kept the base.
- The diffusion term in `march.slang` `cl_light` decays as 1 / (1 + 0.1125 tau) with tau from 4 sun samples, which covers only about 450 m of sun path, so deep points see a truncated depth.
- Real cumulus liquid water rises about adiabatically with height above the base, so the base is optically thin and lit from below by the ground and sky.

## Acceptance criteria

- Diffusion from the optical depth to the cloud top (slab or column estimate, not the truncated sun march) and an adiabatic liquid-water profile in the density, with `base_vprob` removed.
- Valley View at fixed exposure: shaded/sky at least 1.8, bright/sky within 5% of main's, bright/shaded between 2.6 and 3.7.
- Owner-view A/B crop against main shows the same relief and a flat, distinct base; sent to the lead before merge.
- Clouds p99 on the L40S within 0.3 ms of main at the owner view; orbit_shots_check passes.

## Notes

Not started (lead, 2026-12-12).
