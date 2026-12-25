# ADR 0253: Rock formations: one map code and one table of measured numbers

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** geology (field loader, `rock_unmix`, `geology.rock`), and as readers: the app resolve, trees-conifer's stand, shrubs, later terrain-micro (talus) and the rock material

## Context

The rock field knows nine lithology classes from the state map (SGMC, 1:500,000) and one quartzite. On the 1:24,000 map (UGS M-285DM) Mount Olympus is three formations. From the vv014 camera, by the map polygons on the lidar, faces steeper than 60 degrees are 70% Mutual (grayish red to red-purple) and 22% Tintic (white to pinkish gray); the summit is Big Cottonwood quartzite with bands of dark argillite (`docs/research/rocks/tintic.md`, `big-cottonwood.md`).

The state map cannot name them: Big Cottonwood, Mineral Fork and Mutual are one unit (PCs), all Tertiary intrusions another (Ti). Its lines are also several hundred metres off: 30% of the Tintic polygons of the Sugar House sheet are carbonate in our field and 17% loose ground (rock-ophir's count).

## Decision

1. **Code.** Bits 28 to 30 of a cell word, and the same bits of `geology.rock`.z, name the formation within the lithology class, 0 where none is known. They held the topographic code, which ADR 0025 decision 6 put out of use: it reads 3 (factor 1) in all 3,686,400 cells of v21q. `code & 15` keeps its meaning for every reader.
2. **Map.** `tools/build_formation.py` writes a side file, `derived/geology/formation/v1/F18.form` (3.7 MB, one byte per level 18 cell of the field), from the UGS sheets Sugar House, Draper and Fort Douglas and, where they end, Bryant 1990 (USGS I-1944, 1:100,000). `RockField::open` lays it over the field and fills the coarser levels by vote. The rock field's own pages are not rebuilt. Where map and field disagree on bedrock against loose ground, or the map's class has no rock colour in the field, the field wins. `STW_GEOLOGY_FORMATION=0` turns it off.
3. **Table.** `src/formation.rs` is one struct of measured numbers per formation: beds, joint sets with spacing and direction, dip, block shape, colours, shares of stain, varnish and lichen, clasts, roughness. `src/formation_table.rs` lists the formations by (class, formation) with their measured rows from `src/forms/`, and writes the Slang copy `shaders/formation.slang`; a test keeps the two equal.
4. **Colour.** `rock_unmix` multiplies the class's end member by the formation's brightness over the mean of its class. The ratio is measured in the engine's own June albedo: the median of the formation's cells over half rock (`tools/formation_colour.py`), so Mutual is 0.83 of Tintic and the Big Cottonwood argillite 0.89 of its quartzite in luminance. Hue stays the class's: in a 38 m cell it is also the plants' (Weber and Thaynes read green). The library colours in the rows are not used for it: they come from different hands and differ by more than the rocks do. The class keeps the mean the satellite measured, weighted by rock area; the cell keeps its own albedo, since the rest is still the residual (rule 4). Granite is the exception: the index value holds grass and shade, so the class takes the measured Little Cottonwood row (`STW_ROCK_COLOURS=0` keeps the old one). Shale and gneiss have no colour in the field and still draw no rock; `STW_ROCK_COLOURS=1` gives them their rows, not judged yet.
5. **Attitude.** The shared `BED_DIP` and `JOINT_A_NORMAL_AZ` stay. Dip and joint directions per formation are carried in the table and are not drawn until terrain-b and scout-fracture agree and a vv014 pair is judged.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Ids 9 to 15 of the class nibble | Seven are too few, and every reader with nine end members or `lith == 2` breaks |
| Rebuild the rock field from finer polygons | Same picture for colour, but replaces shared data on every pod. Needed later for the rock fraction where the state map calls bedrock loose ground |
| Name the rock from the height along one bed normal (rock-big-cottonwood) | 88% right within 800 m of the summit and sharp below a cell, but wrong where beds turn. A good refinement near Olympus, on top of the map |

## Consequences

Contacts are as sharp as a 38 m cell with a noisy edge, coarser than the thinner argillite bands. The rock material's palette is still the class's: only the mean colour differs by formation. Each formation agent's beds, pebbles and packages are in `src/forms/`, tested and not drawn.

## How we would know we were wrong

A blind pair at vv014 or olympus-air prefers one quartzite; contacts show as 38 m steps; or the mean colour of a slope shifts by more than 5% with distance.
