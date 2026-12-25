# ADR 0174: Near conifers that grew for light, drawn as volumes of needles

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-conifer (near stand)

## Context

ADR 0106 draws conifers within 300 to 420 m as whorled boughs with single needles to about 20 m
and one flat quad per 6 cm of twig beyond. Its boughs follow a drawn shape, not the light: whorls
read as stacked plates, the stem shows through the whole crown, and a dense stand costs several
million triangles.

## Decision

1. **Same tree.** Position, species, variant, height, crown radius, crown base and outline stay
   those of the tree map and of the far spires.
2. **Growth (`stand/src/grown.rs`).** Each archetype is grown year by year. Every year the leader
   adds a whorl and weaker limbs between whorls. Light at each limb and stretch of spray comes from
   the leaf area built so far (one ray up, six slanted ones, Beer's law on a 25 cm grid;
   neighbours of a closed stand darken the slanted ones except on one open side). Limbs extend by the light at
   their tip, stretches below the light compensation point drop their needles for good, limbs
   without needles die and break back.
3. **Drawing (`stand/shaders/sprays.slang`).** A shoot of up to 14 cm is one quad round its
   cylinder of needles. The fragment stage finds which needles cross the ray in six families
   round the twig. Needles merge as pixels grow; beyond about 10 m the needle density along the
   ray decides.
4. **Single needles** of ADR 0106 only within about 4 m, cut from the same shoots.
5. Bark, wood, light and needle constants are ADR 0106's, called, not copied.

## Alternatives considered

| Option | Why not |
|---|---|
| The full growth simulation (`stw-trees-conifer`, growth@5) | Bud by bud, minutes per tree set; its result would still need this drawing |
| A few hundred large spray surfaces per tree | Seen edge on a flat fan vanishes; shoots placed in space keep their volume from every side |
| Ray marched crown volumes | Good beyond 60 m (the far spires do it), no needles or twigs nearer |

## How we will know it worked

Blind reviews against ADR 0106 at the stand and slope poses, triangles per tree, pass time.
