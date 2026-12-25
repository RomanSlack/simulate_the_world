# ADR 0195: Meadows are patches of plant communities

**Status:** Proposed
**Date:** 2026-12-25
**Layers:** flowers (reads ecology, terrain; shares grass's near-vegetation surface, ADR 0101)

## Context

Real slopes and high meadows are mostly broad leaves: leafy herbs in patches, with grass between and flowers above. The first method (flowers-0002) scatters each species in its own drifts and draws a plant only while it blooms, so the green between the flowers is grass and the meadow looks like a lawn with flowers on it.

## Decision

1. The unit is the community. The ground is divided into integer addressed patches (seeds in 4.5 m cells, borders warped, neighbours often alike), about 2 to 15 m across.
2. Integer hashes pick one of 13 communities per patch, weighted by ecology habitat, elevation and wetness. Wetness comes from the shape of the terrain (hollow, aspect, slope) plus planet-fixed noise. Each community has a dominant herb and three companions.
3. Plants stand while they are in leaf. Flowers are a separate share of the plants, by date and elevation.
4. Borders mix plants over about a metre, never colours.
5. The far form is computed from the near meshes: at start-up a stand of every community is rasterised on the CPU from four view elevations, and its visible points are shaded with the plant shader's formula whenever the sun has moved. There is no far colour to tune.

## Consequences

- Near and far agree by construction up to the sampling and the mesh levels. A crate test asks for 5 %.
- Densities, covers and wetness preferences are estimates from photos, not plot data.
- Soil is not used yet: the engine has no soil field that this layer can read. Path: weight communities by it in `community::suitability` once it exists.
- Cost: more leaves near the eye. To be measured before this becomes the default.

## Alternatives

Species drifts with more leaves (flowers-0002): keeps one mixed texture everywhere, no stands. A hand-fitted far tint: drifted from the plants by up to 3 display levels.
