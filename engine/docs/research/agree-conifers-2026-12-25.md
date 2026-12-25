# Do the conifer's forms agree? (agree-conifers, 2026-12-25)

**Version 2.** Code base: foliage train d3962da8. Nothing here was checked against a rendered
picture. Each number says where it comes from:
- **[A]** this lane's CPU twin, `layers/trees-conifer/stand/src/agree.rs`, single trees, 8 seeds.
- **[X]** xc-conifers' separate twin, `stand/tests/near_far.rs` on swarm/xc-conifers.
- **[R]** read from the code, not calculated.

This lane's own run over whole stands never finished (stopped after 900 s, the twin is too slow), so
everything about stands is [X] or [R].

## Forms and ranges [R]
| form | drawn by | range | next form comes in by |
|---|---|---|---|
| A needles | `shoots.slang`, many quads per shoot | to 17 to 24 m at 0.00107 rad per pixel, farther with a longer lens | one distance per tree |
| B whole shoots | `shoots.slang`, one quad per shoot | to 420 to 300 m | per tree, `HANDOVER_M` |
| C spires | `spires.slang`, mapped branch of `stand.slang` | to a pixel of 3.5 to 6 m, or 30 to 120 m inside the map's edge | block by block |
| D stand | `stand.slang`: traced crowns from 0.5 to 1.2 px radius, statistics under that | beyond C | |
| E ground colour | terrain's June albedo; D's ground is solved so that its mean is E at the reference sun from above | orbit | |

The hand-over is at 420 to 300 m, not at 100 m as this lane's brief assumed.

## B to C, one tree at 360 m (pixel 0.385 m, eye 8 degrees above) [A]
Spire over near. Range over trees of 5, 12 and 18 m.

| | Douglas fir | white fir | subalpine fir | Engelmann spruce |
|---|---|---|---|---|
| silhouette area | 1.00 to 1.05 | 0.85 to 0.98 | 0.87 to 1.07 | 0.85 to 0.98 |
| luminance, sun 45, 20 degrees from behind the camera | 1.00 to 1.22 | 1.11 to 1.18 | 0.68 to 1.05 | 1.39 to 1.58 (no 18 m) |
| luminance, sun 45, beside | 0.67 to 0.95 | 0.77 to 0.83 | 0.58 to 0.78 | 1.09 to 1.15 (no 18 m) |
| luminance, sun 45, 20 degrees from in front | 0.34 to 0.54 | 0.35 to 0.49 | 0.30 to 0.56 | 0.59 to 0.66 (no 18 m) |
| blue over green, any sun | 0.29 to 0.42 | 0.33 to 0.46 | 0.28 to 0.49 | 0.39 to 0.48 |

Red over green stays within 0.71 to 1.09.
Sun at 20 and 65 degrees gives the same picture. Sky over sun was assumed (0.09, 0.13, 0.22 of the
sun's weight at 45 degrees), not taken from the engine.

**How far to trust it.** The twin is a copy by hand. Its silhouettes match [X] (near over spire at
10 m: 0.95 1.13 0.88 1.04; here at 12 m: 0.95 1.02 0.93 1.02), and so does the missing blue ([X]: near
2.0 to 2.9 times as blue in sun). `the_twin_copies_the_shader` fails when the copied lines change.
There is no GPU parity test and no render.

## The other hand-overs
| hand-over | step | source |
|---|---|---|
| A to B, about 20 m | the single quad is 1.16 to 1.46 times as bright in sun, with 0.60 to 0.97 of the area | [X] |
| B thinning, 25 to 420 m | silhouette grows by 1.21 to 1.94 (white fir worst), gradual | [X] |
| B to C, cloud | near 1.38 to 1.68 times as bright as the spire, blue 2.9 to 4.1 times | [X] |
| B, 250 to 420 m | near crowns get no shade or hidden sky from neighbours, spires do | [R]; fixed on swarm/fu-conifers |
| **C to D** | mapped forest has 0.12 to 0.37 of the stand's brightness, crowns fill 86 to 97% of that view | [X] |

I first suspected that C to D comes from June albedo counted twice under the spires. [X] shows that is
at most a small part. The crowns themselves differ: a lit spire carries 0.82, the bough depth and
`NEEDLE_LIT`, a stand crown none of them.

**Which side of C to D is right?** Airborne spectra of whole forest from above are 0.031 0.030 0.018
(Douglas fir) and 0.026 0.025 0.015 (spruce-fir; measured-optics.md). The June median of mesic mixed
conifer is 0.038 0.039 0.016 in the same colours, so the stand's mean is about right, a little bright,
and the spires look too dark. That compares a view from above with [X]'s view from 20 degrees, so it
is a pointer, not a proof.

## What was changed
Spires only: sky term `0.42 + 0.28 n.up` to `0.63 + 0.42 n.up`, `NEEDLE_LIT` blue 0.27 to 0.54
(proposal of [X], point 1). Reasons for the blue: near needles 0.39 blue over green, measured needles
0.37, spires 0.18. **Risk:** 0.27 was chosen by eye for vv014, whose air is already blue. Render vv014
and a sunlit seam before merging.

## Left alone on purpose
- **Against the sun** spires have about half the near crowns' light. scout-needles finds the near
  needles' scattered light 1.7 to 10.9 times too strong, so lifting the spires might copy an error.
  Settle the near needles first.
- **C to D** needs its owner's choice (conifer-b): brighter spires agree with June and the airborne
  spectra, but vv014 already has too little dark.

## Not measured
Snow load on each form, trees per hectare per form, shade on the ground per form, and the dark share
of vv014 (0.29 against 0.49). One guess for the last, untested: at 17 km that band is form D, whose
crowns are 3 to 8 times as bright as spires.

`NEEDLE_CALIB` (`near.rs`) no longer reaches a drawn crown. Do not tune it.
