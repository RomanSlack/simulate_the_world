---
id: lighting-gi-0007
layer: lighting-gi
title: "Lighting consistency contract: luma bias per band handoff, with the resolved-scale rule"
status: open
owner:
branch:
claimed_at:
depends: [lighting-gi-0004, lighting-gi-0005, terrain-0006]
metric: lighting.consistency_luma_bias
---

## Goal

Measure spec Decision 4 the way S7 measured terrain:
- render each frame and a one-level-finer reference with lighting on, and compare 16 x 16 block means;
- attribute the bias to its handoff: geometry LOD split, cascade boundary, horizon/cascade overlap, contact-shadow range, or density field to blades;
- prove that the resolved-scale rule counts every occluder scale once.

## Context

Spike S7 ([spikes/s7-consistency/README.md](../../spikes/s7-consistency/README.md)) found that, without lighting, unresolved roughness darkened every split by 0.14 to 0.22 levels. Shadows add a risk: if a coarse node gets a shadow map and also a statistical term for the same scale, it is darkened twice. Coordinate with `terrain` (masking-shadowing of omitted octaves) and `ecology` (`ecology/handoff_luma_step`).

## Acceptance criteria

- The bench metric is implemented on `dive-orbit-to-valley` and on a `meadow-patch` zoom from 1 km to 1 m, with a per-handoff report.
- Fault injection: statistical shadowing applied without honouring `light.resolved_scale` must fail the gate. Honouring it must pass.
- Targets: abs(bias) <= 0.5 8-bit levels per handoff, and cumulative drift <= 2 levels over the Dive. Report the measured value either way.
- A gallery chart of bias per handoff.
- No em-dashes.
