# ADR 0101: Near plants share one surface with grass

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** grass, flowers, micro-plant, apps/stw resolve

## Context

Grass writes near blades into `app.surface_ldr` and `grass.surface`, and the app resolve applies sun visibility, haze and exposure from those two targets. Flowers and the close-up blade need exactly the same treatment. A second pair of targets would cost 24 MB at 1080p and a second branch in the resolve, and petals and blades would drift apart in shadow or haze.

## Decision

`app.surface_ldr`, `grass.surface` and `vis.depth` are the **near-vegetation surface**. Any layer that draws small plants may write them after `grass.draw`, under these rules:

1. `app.surface_ldr.rgb`: forward shade `R * (S * n.l + K)` with the sun weight S and sky weight K the app passes to grass, alpha blended by pixel coverage.
2. `grass.surface.r`: coverage. `grass.surface.g`: coverage times the direct sun's share of the shade. Both alpha blended. The share is the one a grey surface would have under the same geometry: the resolve recovers red, green and blue from it (`sun_share`). `grass.surface.a` (canopy cover of the ground) belongs to grass: plants do not write it. A far tint, which covers ground and draws no plant, joins the canopy instead: r stays 0, b gets its direct share and a its coverage, all alpha blended.
3. Opaque plants write `vis.depth` with a Greater test. A layer that tints the distant canopy writes colour only.
4. A layer whose own ray march already contains the sun shadow writes a direct share of 0, so the frame's coarser shadows are not applied twice (micro-plant below 2 cm).

The names stay as they are, to avoid touching grass and the resolve in this change.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Flowers in their own targets | More memory and a second resolve branch for the same shading |
| Flowers inside the grass crate | Two owners in one crate; grass's cull and mesh code assume blades |
| Visibility buffer for all plants | The better long-term shape (ADR 0011), but it moves every plant layer at once |

## Consequences

New plant layers need no resolve change. Grass can no longer change the meaning of those channels alone. Pass order matters: writers run after `grass.draw`.

## How we would know we were wrong

A plant layer needs roughness, translucency or a normal in the resolve (for example for night light or snow on petals), or overdraw between grass and flowers costs more than a visibility pass would.
