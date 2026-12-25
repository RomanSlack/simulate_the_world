# ADR 0173: Mountain form from erosion that remembers the rock

**Status:** Proposed (lost its blind reviews to ADR 0092: recorded as an experiment, not recommended as default)
**Date:** 2026-12-25
**Affects:** terrain (height pages). Readers of terrain heights: lighting-gi, geology, plants, boulders

## Context

Between about 0.5 and 60 m the survey heights are smooth on steep rock. Its curvature along the
fall is only 0.14 to 0.42 of that across it (docs/research/landform-amplification.md), so ribs
look like pleated cloth. ADR 0092 rebuilds the rock as stacked joint blocks. This is a rival: let
a simulation find the form.

## Decision

`layers/terrain/tools/erosion.py` erodes the survey heights at 2.4, 1.2 and 0.6 m.

1. **Rock memory.** Strength is a solid field of planet-fixed metres and integer hashes: beds
   (dip 52.7 toward 340.1), a gentle joint that splits them into courses with a weak foot, and
   two steep joint families. Every few steps it is asked again at the height where the surface
   stands now, so a cut that reaches a strong bed slows down there.
2. **Water.** Implicit stream power with a threshold, `E = K sqrt(A) S - toll`. Only joints and
   gathered flow can beat the threshold.
3. **Failure.** Rock steeper than its block can hold (24 degrees in a parting, about 80 in
   the strongest bed) falls in steps from the foot up.
4. **Debris** runs down the flow lines, rests at 34 degrees, fills chutes and builds aprons.
5. **Contour smoothing.** Bedrock is smoothed along the contour only. This removes the survey's
   pleats and stops each flow line from cutting its own flute. Ledges run along the contour and stay.
6. **Hold.** After every step a Gaussian correction returns wavelengths over about 50 m to the
   survey. Ground that is quiet in the survey (roughness under 0.6 m) hardly changes.

Heights are rounded to 1/1024 m before each routing decision, and flow choices use integer hashes.

## Seams

A window fades to the survey over 200 cells at its rim, so its border is fixed and meets the survey
without a step. Two overlapping windows do not agree inside, because the hold and the flow area
read far beyond any guard. Make a set in one window. For a whole range, use windows fixed on the
planet that overlap by the ramp: the ramps sum to one (tested), so there is a blend and no step,
but detail in the overlap is a mix of two answers. Not tried yet.

The discrete choices repeat on one machine. Another machine may round the Gaussian differently and
flip a flow direction, so index.json stores checksums of the pages and the code.

## Alternatives

- Joint blocks (ADR 0092): sharper small breakage, but parallel cracks and no debris.
- `landform.py` (scout-landform): one local pass per level, exact across any window, gentler.
- Stream power alone on the survey: tried first, lost both blind reviews, combed the whole face.

## Consequences

- About 100 CPU seconds and 26 MB of pages for 1.8 by 1.8 km.
- Opt-in through `STW_TERRAIN_PAGES`. No engine code changes and no default changes.
- Best sets won vv014 modestly, none won from the air. Branching stays too low.
- Results and limits: layers/terrain/README.md and experiments.jsonl.
