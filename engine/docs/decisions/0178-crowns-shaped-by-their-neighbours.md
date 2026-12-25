# ADR 0178: Conifer crowns shaped by their neighbours

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-conifer (tree map, traced far crowns, choice of near archetype)

## Context

The tree map (ADR 0090) gives every conifer one place, height, species and width, but its far form was one profile per species and a random scale: equal, upright spires from 100 m to several km, and small dark hooks on rock. Photographed stands mix sharp young cones, broad old crowns with round or broken tops, crowns that are full on one side only, thin sick trees, dead leaders and snags.

## Decision

1. After placement, every tree reads the trees within 12 m and the slope it stands on, and gets the light left in eight compass directions (`stand/src/crowns.rs`). Windows are placed four cells wider and cropped, so two windows still agree.
2. The crown follows the light: radius falls to 0.42 of the open side's and the live base rises to 0.46 of the height on the dark side; mean width grows with openness and age around the measured medians (crown-allometry.md). Density falls in shade, and one tree in ten is sick.
3. Leaders are lost with a chance that grows with age and exposure: round, broken, or a bare dead spike. Stems lean downslope on steep creeping soil. Trees on bare rock are shorter, wider at the foot, foliage to the ground.
4. All of it is 32 bits per tree (light 8 x 2, top 2, cut 3, density 3, lean 5, age 2, rock 1), stored behind the map's skip blocks.
5. The far crown is a volume: the ray adds up foliage through drooping boughs of uneven length, with real gaps between them, and stops at an optical depth of 0.7. The shadow ray meets the same volume. The light model of the hit is unchanged (ADR 0091 owns it).
6. **Cover stays the data's.** Shaping shares crown area out, it does not make or lose any: every planet-fixed block of 8 x 8 cells (the parent block of ADR 0166) gets back the area its trees were placed with, counted above 3 m as the lidar counts it. A crown reaches at most 4 m, lean included. Heights measured by lidar stay, and rock does not shorten a tree a second time.
7. **One envelope.** `shaders/crown_form.slang` holds the crown's outline, sides, base, top and lean. The far trace reads it, and the near vertex stages move an archetype's boughs onto it, so a tree keeps its crown through the hand-over at 300 to 420 m. Broken tops are cut, foliage under the lifted base and above a dead leader is left out, sick crowns carry fewer shoots.
8. Contract: `ExtTree::form` and `ExtInst::form` (trees-broadleaf, ADR 0026) carry two words from the placing layer to the layer that draws the foliage. Trees-broadleaf does not read them.
9. The shape is worked out after placement, whichever placement ran, from the trees that are drawn.

`STW_CROWN_NEIGHBOURS=1` turns all of it on, near and far, while it is judged. Without it near trees keep their archetype's width.

## Consequences

- With shaping on 26 MB more per map buffer (two buffers), and the neighbour pass on the CPU at each map build.
- The traced crown costs up to 10 density samples per met tree and pixel where the old cone was solved in closed form.
- Judged, not measured: the shade weights, the leader loss chance, the sick share, density steps and the 0.7 stop. Measured: median widths, outlines, crown base ranges.

## How we would know we were wrong

A blind comparison prefers the old spires at vv014 or in the air view; the dark share of vv014's conifer band falls; or the stand pass costs more than 1.5 times the old one in an uncontended run.
