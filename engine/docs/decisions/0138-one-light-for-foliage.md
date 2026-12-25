# ADR 0138: One light model for every plant

- Status: Proposed
- Date: 2026-12-24
- Deciders: (human, pending)

## Context

Each plant shader guessed the light bounced between leaves, and shade glowed 1.5 to 10 times too
bright ([foliage-light.md](../research/foliage-light.md)). The guesses differed, so brightness also
changed where one drawing method hands over to the next. The resolve then guessed again how much of a
plant's shade was light off sunlit ground, and removed up to 47% of it under a cloud, also from crown
tops that see only sky.

## Decision

1. `layers/materials/shaders/include/foliage.slang` is the only source of light between leaves. A
   layer passes its leaf's reflectance, transmittance and optical depths. `foliage_gain`
   (lighting-gi) is not used where this is.
2. Leaf reflectance is measured ([measured-optics.md](../research/measured-optics.md)) and is used without
   its gloss, which the shader adds as a highlight. `FOL_GLOSS` comes off once: in the table for the
   broadleaf upper side and autumn colours, in the shader for undersides. Leaves are not brightened to
   match airborne forest spectra.
3. A plant states two shares of its shade in the alpha of `trees_broadleaf.surface`: straight sunlight
   and bounced sunlight (`fol_shares`, 5 bits each in [4, 8)). The resolve scales the first by the
   pixel's sun visibility and the second by the cloud and terrain shadow around it
   (`light.sky_vis.y`). The shares are luminance; per colour, half of the sun and sky hue difference is
   used, by eye: all of it turned shaded leaves navy. Writers that still use 1 + share keep the old
   estimate.
4. A far form that is pinned to the terrain albedo (stand, far shrubs) keeps its level; only its shape
   may use the model.

## Consequences

- Near and far agree where both use the model or the same shader.
- Shares are quantised to 1/31: at most 1.6% of a leaf's brightness when a shadow falls on it.
- Any reader of that alpha must handle values of 4 and more (`fol_shares_of`). Today: the resolve and
  `ambient_share` (ADR 0115) in app.slang. A reader that takes `a - 1` compiles and is wrong.

## Alternatives

- A second render target for the shares: exact, but costs a target on every tree pass.
- `foliage_gain`: fitted to open tufts over soil, has no sun direction, depth or transmission.
