# ADR 0092: Cliffs rebuilt from joint blocks

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** terrain (height pages). Readers of terrain heights: lighting-gi, geology, plants

## Context

The 1 m survey is a smoothed top surface. Clefts are filled in, faces are ramps and ledges
are gone, so Olympus looks like stretched clay from 250 m to the valley. Earlier overlays
(terrain-0047) added relief along joints and raised contrast, but the rock stayed soft.

## Decision

`layers/terrain/tools/wasatch_rock.py` rebuilds steep bedrock on Olympus, Twin Peaks and Lone
Peak. Lidar stays the base. Ground that is gentle and smooth in the survey is not touched.

1. **Joints.** The bed normal (-0.53, 0.77, 0.37; east, north, up) was the densest cluster of
   furrow planes in the Olympus survey. The cleft set was picked by hand from weaker
   clusters to match the lean of the clefts. The third set is square to both.
2. **Mass.** Clefts already in the survey are cut deeper. New ones follow the steep joints,
   a few strong and many faint, and stream-power erosion joins them into gullies.
3. **Blocks.** Rock is a stack of blocks of 48, 20 and 8 m bounded by the three sets. A block
   stands if its centre is deep enough under the hill. The surface is the first standing
   block met from above, so faces are planar and tops are ledges. Smaller blocks have fallen
   from it. Shattered and sound zones alternate, and faces that are quiet in the survey stay slabs.
4. **Slabs.** Quiet faces that geology measured as bare rock count as bedrock too (`--rock-field`).
   They lose 80 % of the survey's shallow folds (up to 2.5 m) and shed thin sheets, 2.6 m thick, along
   the joints. Clefts end on cross ledges about 120 m apart, except a few great ones.
   `--ledges` stays an option, off by default.
5. **Talus.** Steep walls shed loose rock that runs down to the angle of repose (35 degrees), so
   chutes fill and spill as fans. The bare-rock field is ranked again on the new ground
   (`wasatch_rock_field.py`) so rock colour, soil and plants follow it; fans count as bare rock.
6. **Levels.** New L24 pages (0.5 m cells) hold the result where rock changed. Coarser levels
   get the mean of the change.
7. **Selection.** `v4` stays the default until a human accepts this ADR; `STW_TERRAIN_PAGES` selects `rock1`.
   The app prints which. `layers/terrain/tools/rock1.sha256` names the one build that every machine should hold.

## Alternatives considered

| Option | Why not |
|---|---|
| Planes fitted to the survey per block (first try) | Brick-regular ribs with soft edges |
| Blocks first, erosion last | Erosion combs the blocks into wavy strands (blind review) |
| Displacement in the shader | Cast shadows, horizon and plants would not see it |

## Consequences

- The cliffs are plausible, not measured. The rms change is 2.0 to 2.6 m, and
  single points move by up to 65 m (Twin Peaks).
- A height field cannot hold overhangs, and walls are at most 6:1.
- Blocks are chosen by integer hashing, but joint positions go through floating-point noise.
  Pages are built once and shipped as data, so machines agree only if they use the same build.
- Sun shadows need the finest visible pages to show the clefts, so the near march reads more
  pages (`NEAR_MAX_LEVELS` 7, 40 steps).

## How we will know it worked

Blind reviews at vv014, olympus-air and Twin Peaks in `layers/terrain/experiments.jsonl`, and
`test_wasatch_rock.py` (repeatable build, parent means, shared edges, untouched gentle ground).
