# ADR 0170: Long shadows from one height field of the ground and what stands on it

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** lighting-gi, trees-broadleaf (one accessor), apps/stw

## Context

At 5 to 15 degrees of sun a shadow is 4 to 11 times as long as its caster is high. Two parts
of the engine fell short of that:

- **Ridges.** The horizon pages hold the horizon of their own texels in 16 directions. At the
  owner's low sun view they give about half of the shadow on the range that a ray cast of the
  same heights gives (lighting-gi-0014: 1.38% against 3.43% at 19:45, 2.36% against 4.85% at
  20:30; at best 0.72 of it, whatever the page size).
- **Trees.** Past the 256 m sun map only bare ground and grass took a broadleaf's shadow (two
  rings of leaf optical depth). Thickets, stands, rock, water and other crowns did not.

## Decision

`lighting.sun` marches one ray per pixel toward the sun over one height field and puts the
result into `light.sun_vis`, which every receiver already reads.

- **Field** (`lighting-gi/src/long_shadow.rs`): four square windows around the camera with cells
  of 1, 4, 16 and 64 m (to 0.5, 2, 16 and 32 km). A cell holds the ground's height from
  terrain's own height query. The two fine windows also hold the crowns: lowest and highest
  leaves and mean extinction, rasterized from the very trees that are drawn. All windows share
  one local frame, so a sun ray is a straight line and curvature is in the heights.
- **March**: blocks of 4, 16 and 64 cells hold their highest top, so a ray jumps over what it
  clears by more than the sun's radius. Ground gives a horizon angle, turned into the share of
  the limb-darkened disc above it. Crowns absorb by the length of path in them. Crowns are read
  from the window whose cells are as wide as the sun's blur at that distance.
- **Who owns which shadow**: closer than two cells the near march and the contact march of
  `lighting.sun`; ground takes the lower of the two answers, so nothing darkens twice. Where the
  field reaches, it replaces the horizon pages (above about 6 degrees of sun; below, a range past
  its 32 km can still hide the sun and the pages stay in). Inside
  the trees' sun map the map owns the crowns' shadows and the field fades in over the map's last
  sixth. A receiver inside a crown leaves that crown to the trees' own shading.
- **`light.far_crowns`** (new, `R8Unorm`): the crowns' part of `light.sun_vis`. The resolve takes
  the best of a blade's neighbours to hide depth noise, which would erase a distant tree's
  shadow, one or two pixels high on flat ground.
- The broadleaf rings (`far_shadow.rs`) are no longer read by the resolve.

The field fades out between 3 and 4 km over the ground and between 0.9 and 0.3 degrees of sun.
Nothing is built above that height.

Windows move by an eighth of their width and keep the ground they had, built on a thread. A
live flight shows one when it is ready, a replay a fixed number of frames
later (hard rule 3).

## Alternatives considered

| Option | Why not |
|---|---|
| More horizon pages, finer or with more directions | measured in 0014 and 0016: finer pages reach 0.61 of the reference, more directions add nothing |
| A larger sun depth map | a texel for a tree at 2 km and one for a leaf at 20 m differ by 100 times |
| Ray tracing the terrain and trees | the reference to compare with (lane `raytrace`), not yet inside the budget |

## Consequences

- Conifers and shrubs still cast through their own passes (stand trace to 130 m, thicket shadows
  to 60 m). They can move into the field, but only together with switching those off.
- Boulders are not in the field. The block sun map holds the near ones.

## How we would know we were wrong

The shadow on the range against `examples/shadow-ref` must rise from 0.5 toward 1 without shadow
where the reference has none. A daytime view must not change. Reject if either fails, or if
`lighting.sun` costs more than 1.5 times what it did.
