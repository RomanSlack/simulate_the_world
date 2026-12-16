---
id: materials-0004
layer: materials
title: Omitted slope variance (LEAN term) so detail does not drift the mean brightness with distance
status: open
owner:
branch:
claimed_at:
depends: [materials-0002]
metric: materials/mean_err
---

## Goal

Normal detail darkens Lambert shading by about sigma^2 / 2 where it is resolved and stops darkening where it is dropped (ADR 0010, research 07 section 3, S7's drift). Carry the omitted octaves' slope covariance (known analytically from the octave amplitudes) into the shading so the rendered block mean is the same with and without the detail at every footprint, including grazing sun where the clamp at n.l = 0 breaks the small-slope approximation.

## Acceptance

- `materials/mean_err` under 0.5 levels mean and 2 levels worst 16 x 16 block at frames 3400 to 5100 of `dive-orbit-to-summit`, at the default sun and at a 5 degree sun (`--utc` with a low sun).
- No change in cost beyond 0.02 ms.
