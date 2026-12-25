# ADR 0141: Trees above the ridge lines

- Status: Proposed
- Date: 2026-12-24
- Layers: trees-conifer (stand), render-core (depth input of the temporal filter), apps/stw (order)

## Context
The far forest is shaded on pixels that hit ground. A tree on a crest was therefore cut off at the
terrain's edge, and every distant ridge ended in a clean bare line, against the sky and against
farther land. A 16 m tree at 5 km is about 5 pixels tall in the owner's telephoto.

## Decision
Three passes after the clouds and before the temporal filter (`stand/src/skyline.rs`,
`stand/shaders/skyline.slang`):
1. `crests`: each screen column is walked from the bottom up. Where the ground jumps back (more than
   40 m and 4 times the step of the row below), that row is a crest. Each pixel gets the nearest and
   the newest crest below it whose trees (28 m at most) could reach it.
2. `skyline`: for such a pixel the stand shader runs at the **crest** pixel, with the ray of the pixel
   above it. Mapped trees (ADR 0090) are traced from 90 m behind the crest, four rays per pixel;
   lattice crowns (ADR 0091) from 25 m behind. Where a crown is below a pixel, `veg_skyline`
   (ADR 0118) gives the mean opacity. Cover, species, height, colour, snow and season are the ones
   of the slope in front, so nothing new is placed, and bare rock and ground above tree line stay bare.
   Haze and the clouds in front are those of the crest's distance.
3. `skyline_over`: blends over `color.hdr` by opacity and writes `trees_conifer.front_depth`
   (`vis.depth` with these trees in it), which the temporal filter now reprojects with.

Oak, maple and aspen thickets, drawn as a sheet on slopes, are drawn as rounded crowns here: seen
against what lies behind, their outline is what shows.

## Alternatives
- Writing the trees into `vis.depth` before shading: every pass would see them, but a pixel is then a
  tree or not, and crowns near a pixel in size flicker. No ground data exists at a sky pixel either.
- Raising the terrain by a canopy height (shell): smooth outline, no crowns.
- Instanced crowns along silhouettes: needs a CPU or GPU list of silhouette edges every frame, and a
  second renderer to match the traced trees.

## Limits
- The screen column stands for the vertical: with strong roll the crest is searched along the wrong line.
- At most two crests per pixel.
- Trees rooted more than 90 m behind a crest are not found.
- Lakes do not mirror these trees.
