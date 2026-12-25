# ADR 0106: Near conifers as wood, twigs and single needles

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-conifer (near stand), trees-broadleaf (hook for the extra trees)

## Context

Within 300 to 420 m the conifers of the tree map (ADR 0090) were drawn by trees-broadleaf as
0.4 to 0.8 m alpha-tested needle cards on straight limbs. From inside a stand they read as
stamped fans on bare poles.

## Decision

1. **The same tree.** Position, species, height, crown radius and crown base still come from
   the tree map. Only the drawing changes.
2. **Growth.** Five species, 11 archetypes each. Whorled boughs with a species habit (drooping
   spruce, short stiff fir, wide Douglas fir), side twigs in the plane of the bough, dead
   limbs below the crown, cones, lichen, a root flare that follows the ground.
3. **One 16 byte record per 6 cm of twig** ("shoot"), pulled in the vertex shader, which makes
   the needles. Needles per shoot follow the distance, so a needle stays about a pixel wide.
   Beyond about 20 m a shoot is one quad. Beyond that shoots are thinned in random order and
   widened to keep the area (Cook et al. 2007, as in ADR 0094).
4. **Light.** Each shoot holds its optical depth to the crown surface along fixed axes. The
   tree sun map gives blockers from other trees. Needles have two faces, stomatal bands, and
   transmission. Needle and bark reflectances sit near the `optics` lane's measured spectra.
5. **Bark** is relief in the fragment shader, in metres on the stem, per species: furrows that
   fork and rejoin (Douglas fir, white fir), loose scales (spruce), smooth bark with resin
   blisters (subalpine fir), checked grey wood (snags). It fades out by pixel footprint.
6. trees-broadleaf still places the extra trees and passes the visible ones on through
   `TreesBroadleaf::with_extra`. It no longer draws them.

## Alternatives considered

| Option | Why not |
|---|---|
| More or finer needle cards | Parallax and silhouette stay flat, overdraw grows |
| Needle meshes per level of detail | Memory, visible switches |

## Consequences

- Two more passes, `trees_conifer.shoots_sun` and `trees_conifer.shoots`. Several million
  triangles in a dense stand. Cost is in the layer README and needs an exclusive timing on
  the reference machine before acceptance.
- Limber pine needs a species id in the tree map before it can be drawn.

## How we will know it worked

Blind photo reviews in `experiments.jsonl`, the handover at 300 to 420 m, and pass times.
