# ADR 0122: Foothill front: one colour family, straw openings, measured patch spectrum

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** shrubs; terrain's slope cover should follow with the same cured share

## Context

At vv009 (17 km) and from 300 m, the oak slopes read as green camouflage on white and lime paint. Measured on the images:

- Luminance standard deviation over mean, vv009 lower slopes: photo 0.10 to 0.15, engine 0.23 to 0.38.
- Canopy hue r/g: photo `refs/olympus/ascent-05` 0.95, engine 0.70. Whole oak crowns from above measure 1.05 (optics lane). Darkest 5% of the canopy: photo 0.049, engine 0.010 to 0.025.
- Openings came out near white or lime. The gap solve scales the 30 m albedo up where the canopy is darker than the cell, and the slope cover's green forbs came along with it.

## Decision

1. Canopy hue: the converted band means times 1.08 / 0.96 / 0.76, about 0.036 / 0.041 / 0.017 (r/g 0.87). It stays short of the measured 1.05: at 1.05 the slope reads brown. **Not adopted on swarm/shrubs:** blind review found the low flight khaki in June and vv014 r/g rose to 0.79 (photo 0.67 to 0.70), so the hue stays at 0.95 / 0.96 / 0.72 there (experiments n22, n23).
2. Openings on oak slopes have a soft luminance ceiling of 0.105, about 2.5 times the canopy, and turn 55% towards the hue of cured steppe (0.099 / 0.075 / 0.043) with the cured share of the day (`grass_cured`).
3. More light inside the canopy: extinction 0.65 per metre (was 1.0), shade floor 0.82 (was 0.62). Clone mounds past the crowns are 1.5 times steeper.
4. Patch noise grows with wavelength to the power 0.2 (was 0.35).
5. The near leaf crowns (`shrubs.near`) go over to the canopy's level between 35 and 130 m: leaves times 0.66 / 0.62 / 0.66 at the far end. Just before the handover they were 1.86 times as bright in green as the crowns behind them, now 1.10 (one view, July noon). A fitted factor, not a model: fewer, larger leaves shade each other too little.
6. Leaf relief on the ray-traced oak crowns is about half as strong (ray bend 0.07, normals 0.3, cavities 0.45; were 0.14, 0.55, 0.75). At the old strength crowns read as torn, flat flakes at 60 to 300 m (blind review).

## Evidence for the patch spectrum

Six NEON REDB canopy height tiles were read (1 m, provisional, CC0), four used in the fit. Canopy over 0.5 m, cell mean over 38 m removed, variance per octave from 2 to 64 m. Squared log error of the noise model alone: exponent 0.35 gives 1.0, 0 gives 1.7, -0.35 gives 7.4, and a peak at the 8 to 16 m clone size gives 5.2. So the first idea (a clone-size peak) is wrong, and 0.35 is right for noise alone. The pass also shifts the threshold by concavity and aspect, which clumps the pattern at 50 to 200 m a second time. Exponent 0.2 is a judgement by blind review for that sum: 0 was calmer at 17 km, but broke the clones into equal crumbs at 300 m.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Canopy at the full measured r/g of 1.05 | Slopes read brown in the image |
| Maple against oak tone over 64 to 128 m | Teal and yellow bands at 300 m |
| Patch noise peaking at the clone size | Contradicted by the canopy height tiles |

## Consequences

- The cell mean is no longer held where openings hit the ceiling: such slopes are darker than the 30 m albedo. NEON says that albedo is 24 to 39% too bright on closed thickets.
- The curing dates are not measured.
- Winter views use the same openings colour under the snow pass, unchanged otherwise.

- vv009 is no reference for the contrast or the blue of brush: its photo has a lens or window veil (valley-haze.md on swarm/scout-haze). With that veil computed in front of our picture, std / mean on the hill boxes is 0.111 / 0.140 / 0.161, the photo has 0.103 / 0.157 / 0.157, without it 0.248 / 0.314 / 0.359 (run vf-12).

## How we would know we were wrong

The same octave test on the rendered cover (`--shrubs` debug view 2, from above) against the tiles, with the terrain shift on.
