# ADR 0145: One light for every surface at a point

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** lighting-gi (`light.sky_vis`), apps/stw resolve, trees-conifer stand, shrubs, water-lakes, water-rivers, ocean (`water_sky.slang`)

## Context

Each surface worked out its own sun and sky. At one point the rock, the tree, the grass blade, the foam and the lake then disagreed (`docs/research/light-audit.md`, findings 6, 7, 8 and 11):

- The sky factor existed in three copies. Trees, blades, foam and lakes had none and took the whole open sky at the bottom of a gorge.
- The stand and the shrubs divided terrain's colour by a floored shade from a depth-derivative normal. The albedo came out too dark on some slopes and speckled on all of them.
- Water took the sun at three single wavelengths. Land integrates over the bands, goes by height, fades at sunset and dims in rain.

`light.sky_vis.z` is traced for the pixel's normal. On a leaf, a blade or a wave the depth has no useful normal, so those surfaces could not use it.

## Decision

1. `light.sky_vis.x` holds the sky a level receiver sees over the terrain: the mean over the azimuth sectors of cos^2 of the horizon's elevation, 1 where no horizon page covers the pixel. No normal enters it. It was a constant until now, and no code read it.
2. `layers/lighting-gi/shaders/one_light.slang` holds what every surface shares, and nobody keeps a copy: `terrain_shade` (albedo from terrain's colour), `sky_on_ground` (surfaces with a normal), `sky_on_level` (plants, foam, water), `over_the_horizon` (what a mirror ray under the horizon sees) and `sun_height_entry`.
3. The stand and the shrubs read `terrain.normal`.
4. Water reads the land's sun as a table by height (`sun_e` in both water frames). The atmosphere's own three-wavelength `sun_radiance` stays for what is in the air.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Use `sky_vis.z` on plants | Traced for the leaf's depth normal: black and white specks |
| A new target for the level sky | 8 bits were free in `sky_vis` |
| Every pass writes albedo and one resolve lights all | The right end state. It changes every layer's output, so not in one step |

## Consequences

- A tree in a gorge darkens with the ground under it. In shade the picture gets darker, and the meter opens a little.
- `sky_on_level` assumes one ground colour for the light that comes back from the hidden part of the sky.
- The stand and the shrubs are shaded with the ground's sun, and the resolve corrects them for height with an assumed mean cosine of a half.
- lighting-gi's contract said `sky_vis` xy would be a bent normal. It was never written. A bent normal now needs another target.

## How we would know we were wrong

Trees at a cliff foot measured darker, relative to the ground beside them, than in photographs of the same place.
