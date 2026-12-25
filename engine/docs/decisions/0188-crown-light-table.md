# ADR 0188: Light inside crowns from a traced table

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** materials, trees-broadleaf, the app's resolve (alpha of `trees_broadleaf.surface`)

## Context

Every plant shader guesses the light that reaches a leaf by way of other leaves, the sky seen past
the crown, and the ground. ADR 0138 (swarm/foliage-light) replaces the guesses by one fitted function
of depth in a flat canopy. A single tree is not a flat canopy: light enters from the side and from
below, and the sunny side differs from the far side at the same depth.

## Decision

`stw_materials::crown_light` traces photons through generated crowns (small two-sided discs in
clumps, a unit sphere) when the engine starts, and stores what the leaves of each part of the crown
receive. No file is stored: the table is a pure function of the code and a seed.

- Axes: place in the crown (radius, cosine to the light), optical radius of the crown.
- Each cell holds a mean and a flux vector, so a leaf's own direction stays free.
- Orders of scattering are apart. Order k scales with (leaf reflectance + transmittance)^k, so one
  table serves every species, tint and season.
- Straight sunlight is not in the table: the engine's shadows take it alone. The table gives only the
  share of seen leaves in the sun by the angle between sun and eye (the hot spot).
- Light from the ground is the sky table upside down.

The surface's alpha states two shares, straight and bounced sunlight (the code of ADR 0138), so that
a local shadow takes the first and only a cloud takes the second.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Fitted function of depth (ADR 0138) | A rival on the same fault: judged blind against this one |
| Table over view angle for whole crowns | Leaves are drawn one by one, so the view angle comes from geometry |
| Trace each species' own crown | About 50 crowns to trace at start; the round crown is stretched to theirs instead |

## Consequences

The start needs a trace: 1.7 to 3.9 s on a busy pod with eight threads, now at most four. The vertex
shader makes about 32 more buffer reads per leaf corner. Readers of the surface's alpha must know
values of 4 and more.

## How we would know we were wrong

A blind review that prefers the old terms near or far, or a tree whose shade side against its sunny
side differs from photos by more than the old terms did.

## What is known and what is not

Known, from one build (f4ae468b) with `STW_CROWN_LIGHT` 0 and 1 in one binary on one pod: five of five blind
reviews chose the table, one clearly and four narrowly. The report example shows that no order returns more light than was
caught, and 1.6 to 7.4% noise per cell (rms, 100,000 photons in each of 8 crowns).

Not known: the merge with the later swarm tip, variants 2 and 3 and `tests/crown_light.rs` have never been built or run. The
comparison with ADR 0138 at the same poses was not rendered. The GPU cost is indicative only. The table is off by default until then.
