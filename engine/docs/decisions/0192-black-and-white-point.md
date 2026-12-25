# ADR 0192: A black and a white point per scene, as a raw converter sets them

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `camera-optics` (one parameter, one function in `finish`), `apps/stw` (exposure state, `--develop points|off`), every daylight picture if accepted. Scoring stays on `off`.

## Context

Close ground looks flat: darkest percent near code 60, brightest near 170, photographs 24 and 217. The question was whether the light, the scene or the camera is at fault. Measured on the linear picture before the camera (`tools/scene_contrast.py`, pictures averaged to 512 px as the raw files are), stops between the 1st and 99th percentile of luminance:

| Scene | Engine | Photographs, before their curve |
|---|---|---|
| Ground at the feet, cloud shade (owner-ground) | 1.82 | 4.4 (5 raw files of close grass and leaves, 3.0 to 4.7) |
| The same in full sun, no clouds | 2.60 | 4.4; 5.9 for 7 sunlit JPEGs of bunchgrass, curve inverted |
| owner, land only | 3.12 | 3.8 (lowest 40% of 17 raw landscapes, 1.3 to 5.6) |
| valley-trees, land only | 3.70 | 3.8 |
| vv014, land only | 3.44 | 4.4 (its own photo, curve inverted) |

Published ranges for whole scenes: 126 outdoor scenes average 160:1 (7.3 stops), 28:1 to 780:1 (Jones and Condit 1941, as reported by McCann; the paper itself was not read). They measured the extremes with a spot photometer, so their figure is not comparable with percentiles of averaged pixels and only shows the direction.

So 1.8 to 2.6 stops are missing in the **scene** at the feet, 0.1 to 0.9 in the wider views, and cloud shade explains only 0.8 of it. **The camera curve removes nothing:** DoRF puts the engine's 1.82 stops on codes 63 to 171; the median of 92 cameras would give 61 to 158.

What real cameras do (92 daylight raw files against their own JPEGs):

- They do not stretch flat scenes. Slope against scene contrast has exponent -0.02 (90% -0.09 to 0.04). Slopes run 0.90 to 1.10 (p10 to p90), at most 1.40.
- They do not favour the land. Metering the lower 3/5 of the frame predicts their brightness no better than a constant (0.73 against 0.72 stop residual). Highlights do: brightness = 1.05 - 0.47 x (98th percentile over the average), residual 0.53.

The highlight meter with the median curve is therefore the faithful camera, and it lost its blind reviews (below). The step that helps is the photographer's, in the raw converter.

## Decision

1. `DevelopPoints`: the frame's 1st and 99th percentile, already in the meter's histogram, are moved outwards to where they sit in photographs (2.70 stops under and 2.28 over the meter, medians of 17 raw landscapes). The bend grows from nothing at the metered level to its full amount at the percentile, so middle tones and exposure stay.
2. The black end is stretched by at most 1.40, the steepest of the 92 cameras, the white end by at most 1.20. The 1.20 was chosen after blind reviews: 1.40 made sunlit rock chalky on vv014. A scene that has the range is left alone, so the correction fades out by itself as contact shade and highlights in the scene improve.
3. Bent half per channel and half in luminance: per channel alone turned dry grass orange (two critics). Luminance alone was not tried.
4. One rule and the same constants for all views, eased four times slower than the exposure, off at night and in space.
5. It is a development, not a measured camera. Off by default (`--develop points` turns it on; any `--look` ignores it). It won against the light of 2026-12-25, but lane `clouds` replayed it on its brighter cloud light and found shaded grass darker (code 52 to 45 on owner, 36 to 36 on valley-trees), which is the critics' largest remaining complaint. The default is to be decided by blind review on that light, against that lane's local tone proposal.

## Evidence

Blind reviews against the current default, one dump per view, tone only:

| Variant | owner-ground | owner | valley-trees |
|---|---|---|---|
| Highlight meter, median curve | old (with slope 1.10) | old | old |
| Stretch to the photo's full range (2.1) | old, modestly | | |
| One slope for both ends, at most 1.40 | new, clearly | old | |
| Black and white point apart, both at most 1.40 | new, clearly | new, modestly | new, small margin |
| **The same, white at most 1.20, half the colour gain (this ADR)** | **new, moderately** | not judged against the default; half colour gain beat the line above by a hair (white is 1.00 here) | new, narrowly |

The final version also won on owner-lowsun (by a hair) and vv001 (modestly). vv014 against its own photo: new, modestly, with white at 1.40; 1.20 then beat 1.40, small but clear. Limits: all pairs are one linear dump developed twice in numpy, the live shader (its version with white at 1.40) agrees within 4 codes at the 1st, 50th and 99th percentile on six views; one critic recognised the reference picture in the last owner-ground round, so that verdict is not fully blind.

Codes, 1st / 50th / 99th percentile of the frame:

| View | Before | After | Photo |
|---|---|---|---|
| owner-ground | 63 / 117 / 171 | 47 / 116 / 180 | 24 / 89 / 217 (5 raw files' own JPEGs) |
| owner | 36 / 127 / 249 | 22 / 127 / 249 | |
| valley-trees | 22 / 168 / 224 | 22 / 172 / 238 | |
| owner-lowsun | 28 / 124 / 176 | 22 / 124 / 187 | |
| vv001 | 44 / 115 / 157 | 28 / 115 / 164 | |
| fresh-snow, blanche-golden (live, white at 1.40) | 23 / 132 / 245, 25 / 96 / 247 | 19 / 132 / 245, 24 / 96 / 248 | |
| vv014 | 39 / 130 / 204 | 24 / 131 / 218 | 24 / 109 / 215 |

## Alternatives considered

The highlight meter was judged; the other three were set aside by reasoning, without a picture.

| Option | Why not (or why later) |
|---|---|
| Land-weighted metering | Real cameras do not do it, and brighter land under a white sky should burn the clouds |
| Highlight meter (`--meter highlight`) | Fits the 92 cameras best but greys the clouds and veils the ground here; kept as a flag |
| Veiling glare tied to the bright area | It can only lower contrast, which is what is missing |
| Local contrast | A lens and a sensor add none. Lane `clouds` replayed a local tone step (large scale contrast x0.75) that lifts shaded grass where this one darkens it: worth a direct comparison |

## Consequences

- owner-ground still shows 47 where close-up photos show 24. The rest is the scene's: dark gaps inside the tufts, contact shade, bright dead stems.
- Shaded ground gets slightly darker when its frame has shallow blacks (owner: median land code 64 to 56). The sky to land ratio is a light error (`shade-truth`), not fixed here.
- Bending each channel shifts the clear sky towards violet (critics on vv014 and owner-lowsun), and vv001's bushes show more speckle.
- The black point depends on the view: at one spot and time x1.09 looking up, x1.25 and x1.35 level, x1.40 down. Computed from the logged meter values, not seen in motion: ground at owner-ground's metered level (703 cd/m2) drops 2.66 stops when the camera looks up (4456 cd/m2) by the frame meter alone, and 2.90 with the black point. Steadier exposure is ADR 0116's subject.

## Not checked

The final constants in the live engine, the tree merged with `swarm/camera` (not compiled), steadiness while turning, twilight, and GPU cost (two log2 and one exp2 on vectors per pixel, not timed).

## How we would know we were wrong

- Blind reviewers prefer `off` on natural views once the scene's own contrast is right.
- A slow turn on the spot shows the shade breathing.
