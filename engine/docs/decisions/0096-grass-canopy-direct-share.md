# ADR 0096: Grass publishes the direct share of its ground shade, and resolve softens thin-blade sun

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** grass, ground-litter, apps/stw resolve

## Context

`app.surface_ldr` carries shaded colour, and the resolve scales it by the traced sun and sky. For canopy pixels the resolve used to split the shade into sun and sky with the ground normal. The canopy pass had already shaded its tuft shadows, so the resolve darkened them a second time: at the June 21 UTC bench pose the darkest 3% of the ground was 33,29,21 (8 bit) against a median of 183,164,130.

Blades are thinner than a pixel. One traced sun ray per pixel starts from a normal rebuilt from depth, which has no meaning on such a strip, so seed heads and fallen stems came out black in full sun.

## Decision

1. `grass.surface` b holds (1 - r) times the direct sun's share of the canopy and ground shade (r is blade coverage). The resolve divides by 1 - r and scales only that share by sun visibility. light-01 reached the same contract independently on the same evening; the two are merged.
2. The share is a luminance number. The resolve turns it into a share per colour channel with the sun and sky weights, so a cloud shadow turns bluer instead of orange.
3. For blade pixels, and for canopy pixels within 30 m, the resolve averages sun visibility over 8 neighbours. A clump is porous at that scale.
4. The interspace ground lives in `ground-litter/shaders/steppe_floor.slang` and is included by the grass canopy pass.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Two targets, sun and sky shade apart | Exact, but one more full-size target and a wider blend for every blade |
| Trace several sun rays per blade pixel | Cost grows with grass cover, and the normal is still wrong |
| Keep tuft shade out of the canopy pass | Loses the contact shade under tufts, which the traced shadow cannot resolve past a few metres |

## Consequences

Any pass that writes `grass.surface` must fill b. Sharp shadow edges thinner than about 3 pixels are blurred on blades and on grassy ground near the eye.

## How we would know we were wrong

Shadow edges from trees or rocks look soft or haloed on near grass, or b is missing in a debug view while clouds pass.
