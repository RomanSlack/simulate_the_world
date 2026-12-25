# ADR 0174: Near conifers that grew for light

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-conifer (near stand)

## Context

ADR 0106 draws conifers within 300 to 420 m as whorled boughs with single needles to about 20 m
and one flat quad per 6 cm of twig beyond. Its boughs follow a drawn shape, not the light: whorls
read as stacked plates and the stem shows through the whole crown.

## Decision

1. **Same tree.** Position, species, variant, height, crown radius, crown base and outline stay
   those of the tree map and of the far spires.
2. **Growth (`stand/src/grown.rs`).** Each archetype is grown year by year. Every year the leader
   adds a whorl and weaker limbs between whorls, two in five of them short, so that the stem is
   hidden. Light at each limb and stretch of spray comes from the leaf area built so far (one ray
   up, six slanted ones, Beer's law on a 25 cm grid; neighbours of a closed stand darken the
   slanted ones except on one open side). Limbs extend by the light at their tip, stretches below
   the light compensation point drop their needles for good, limbs without needles die and break
   back.
3. **Drawing, wood, bark and light** are ADR 0106's, unchanged. Snags keep its growth too.

## Alternatives considered

| Option | Result |
|---|---|
| Shoots as volumes of needles (one quad round the cylinder, needles or needle density found per pixel; commits 72681b3e8 to 9819fd1ee, judged at eeb6ab660, `stand/shaders/sprays.slang`, not compiled) | Lost three blind reviews of three: beyond about 5 m at 1080p the needles merge and the shoots read as lobed leaves |
| The full growth simulation (`stw-trees-conifer`, growth@5) | Bud by bud, minutes per tree set |
| Ray marched crown volumes | Good beyond 60 m (the far spires do it), no needles or twigs nearer |

## How we will know it worked

Blind reviews against ADR 0106 at the same poses, renders and crate tests at commit 282e48905: won
four of four (single tree at 30 m, stand at 100 to 250 m, inside a stand, slope), mostly by a modest
margin; vv014 a tie, as wanted. Pass p50 over five views, RTX 4090, shared: 5.03 to 6.40 ms.

Not known: the clean-up after 282e48905 has not been compiled; the hand-over to the spires (300 to
420 m) was not looked at in motion, and the spires were fitted to the old leaf area. Still wrong
with both forms: lit pale stems inside the crown, too light a stand.
