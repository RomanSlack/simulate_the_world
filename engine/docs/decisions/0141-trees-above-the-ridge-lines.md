# ADR 0141: Trees above the ridge lines

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-conifer (stand), render-core (depth input of the temporal filter), apps/stw (pass order)

## Context

The far forest is shaded on pixels that hit ground. A tree on a crest was therefore cut off at the
terrain's edge, and every distant ridge ended in a clean bare line, against the sky and against
farther land. A 16 m tree at 5 km is about 5 pixels tall in the owner's telephoto.

## Decision

Four passes after the clouds and before the temporal filter (`stand/src/skyline.rs`,
`stand/shaders/skyline.slang`):

1. `crests`: each screen column is walked from the bottom up. Where the ground jumps back (more than
   40 m and 4 times the step of the row below), that row is a crest, up to 8 per column. Each pixel
   gets up to two crests below it whose trees (28 m at most) could reach it.
2. `crest_stand`: the stand shader runs once at every crest: cover, crown size, share of broadleaf
   trees and light, the same as on the slope in front.
3. `skyline`: mapped conifers (ADR 0090) are traced along the pixel's own ray from 90 m behind the
   crest, four rays per pixel. Trees the map does not hold stand one at most per cell of the map's
   planet-fixed lattice, within 18 m of the crest line. Each takes its size, light and foot from the
   crest in its own column, so a tree is one shape. Where a crown is below a pixel, `veg_skyline`
   (ADR 0118) gives the mean opacity. Haze and the clouds in front are those of the crest's distance.
   The canopy there is uneven in height over about two pixels. Bare rock and ground above tree line
   have no cover, so they stay bare. The cover used is the lesser of the crest and the slope 12 rows below.
4. `skyline_over`: blends over `color.hdr` by opacity, draws the trees' feet over the top three rows
   of their own ground (the clouds' rebuild leaves light of the sky there), and writes `trees_conifer.front_depth`
   (`vis.depth` with these trees in it), which the temporal filter now reprojects with.

`STW_SKYLINE=0` turns the passes off.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Write the trees into `vis.depth` before shading | Every later pass would see them, but a pixel is then a tree or not, and crowns near a pixel in size flicker. A sky pixel has no ground data either. |
| Raise the terrain by a canopy height (shell) | Smooth outline, no crowns. |
| Instanced crowns along silhouettes | Needs a list of silhouette edges every frame and a second renderer that matches the traced trees. |
| Volume crowns (ADR 0091) traced past the crest | Tried: the ground plane of a crest pixel is nearly edge-on, so crowns became vertical stripes. |

## Consequences

- Broadleaf crowns on a crest are simple lumpy domes, not the volume crowns of the slope, and are not
  the same individual trees as there. Mapped conifers are the same trees.
- The screen column stands for the vertical: with strong roll the crest is searched along the wrong line.
- At most two crests per pixel. Trees rooted more than 90 m behind a crest are not found.
- Water does not mirror these trees, they cast no shadow of their own, and passes other than the
  temporal filter (depth of field, snowfall, sky visibility) still see what lies behind them.
- The pass reads the stand shader, so a new binding of `stand.slang` must also go into the layout in
  `skyline.rs`. Bindings 30 to 36 of set 0 belong to `skyline.slang`.
- Cost, shared RTX PRO 4500, indicative, p50 against the stand pass: vv014 1.5 of 2.2 ms, ridge views 1.5 of
  4.1 ms at a quieter moment; 0.24 to 0.67 of the stand over all runs. An exclusive timing on the
  reference card is due before this is accepted.

## How we would know we were wrong

Teeth that crawl or pop along a ridge in a flight, trees on ridges that are bare in a photo from the
same place, or a cost that does not fit the forest's share of the frame.
