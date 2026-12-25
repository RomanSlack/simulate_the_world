# Clouds and air: which part of which rival to keep

port-clouds, 2026-12-25, version 2 (01:14). Read: `swarm/clouds` 94df50ff, `clouds-b2` 9e7b0471, `clouds-b3` 62760013, `scout-clouds` 8c00a52c, `scout-cloudstats`, `agree-clouds` 9effd046, `shade-truth` f5c635ff, `haze-b2`, `air-distance`, `scout-haze`. No picture was made for this page.

**Answer.** The simulated clouds need not ship. What they teach fits in six numbers, and aircraft, satellite or photos back three of them:
0. **The largest gap is the outline.** Slices of our clouds of 0.3 to 4 km2 have 1.2 to 1.3 times the outline of a circle, the solver's 2.8 to 3.6 times. Ours are also equally wet everywhere at one height, the solver's differ by a factor of two. No switch here cures that; it needs a rougher edge field in `clouds`, or a sum of plumes like `clouds-b2`'s, whose outline nobody has measured (its build failed at the linker) and which loses to `clouds` as it stands.
1. Water levels off with height: `0.6 g/m3 x tanh(z / 500 m)`, not `0.6 g/m3 per km` without end. Built: `STW_CLOUDS_WATER=1`.
2. Undersides are flat: 75% within 80 m of the base. Ours may rise 420 m by its constant, but only 1% rises over 200 m, so this changes little: columns more than 100 m up go from 24% to none. Built: `STW_CLOUDS_BASE=1`.
3. A tall cloud is a wide low body with a narrower column on it, not a dome. For `clouds-b2`.
4. A cloud is full of water two cells (80 m) in from its edge; the solver cannot say more, aircraft say 3 to 25 m.
5. Lives are 1 to 4 minutes below 1 km2 and about 10 minutes or more above; `clouds-b2` uses 18 to 43 for every plume.

## The numbers

Solver: `clouds-b3`'s `les.py`, my statistics of its first 38 frames (45 to 82 min, one a minute, 256 x 256 x 128 cells of 40 m, cover 0.17 to 0.26). Tool: `layers/clouds/tools/cloudstats/stats.py`. Cloud = more than 0.013 g/m3.

| Quantity | Solver | Measured elsewhere | `clouds` now | Take |
|---|---|---|---|---|
| Mean water in cloud at 100 / 220 / 420 / 620 / 820 / 1,020 / 1,420 m over the base, g/m3 | .135 / .256 / .417 / .531 / .604 / .646 / .659 | peak water over adiabatic falls from near 1 at the base to about 0.2 at 1,524 m [1]: 0.37 with our 1.2 g/m3 per km | .06 / .13 / .25 / .37 / .49 / .61 / .85 | `0.6 tanh(z / 500)`: .118 / .248 / .412 / .507 / .556 / .580 / .596 |
| Underside over the cloud's own base, clouds over 0.3 km2, inside the rim | median 40 m, 75% 80 m, 90% 440 m (shelves aloft) | scatter 8 to 15 m on five clouds, 70 m on two ragged ones [2] | bound 420 m; measured 75% within 80 m, 90% within 160 m, 24% over 100 m | at most 80 m |
| Area at 5, 15 .. 95% of the height, share of the widest level, clouds over 1 km tall | .94 .78 .60 .48 .38 .34 .33 .31 .18 .04 | not found | .07 .80 .99 .86 .72 .54 .43 .26 .10 .01 (one cloud); dome by formula `(1 - u^2)^2` | body to 40% of the height, then a column of a third of the area |
| Height over width: 0.3 to 1, 1 to 3, over 3 km2 | .51, .53, .68 (lid, see limits) | .20 to .58, medians .30 and .40, photos [2]; .25 to 2, radar [3] | from the dome: 1.1 km tall at 1 km from the edge | .3 to .6; not higher |
| Water 1 / 2 / 3 cells in from the edge over the water at 6 cells, 620 m up | .57 / .85 / .90 | "edges are frequently as wet as the centre" [1]; 0.5 g/m3 within 3 to 25 m [4]; 15 m in photos [2] | .70 / .97 / .99; skin 25 m, up to 270 m near rims | 25 m on bodies. The solver's cells are too coarse to argue |
| Nearest neighbour, clouds over 0.1 km2 | 1,360 m (800 to 1,650) | 1,730 m (1,300 to 2,460), 500 m and wider [2] | coverage octaves of 8 and 4 km | the measured one |
| Outline over that of a circle, slices of .26 to 1 and 1 to 4 km2 | 2.8, 3.6 | not found | 1.24, 1.32 | the solver's; a check for any new shape |
| Water at 420 m: median, 90%, 99%, g/m3 | .47, .63, .88 | "wet" and "dry" clouds, wide scatter [1] | .23, .25, .25: one value everywhere | cores wetter than the rest |
| Optical depth of cloudy columns, median | 13 | not found | 28; 38 with both switches | not measured |
| Whole life by largest area: under .1, .1 to .3, .3 to 1, over 1 km2 | 1, 2, 2.5, 8 min; 7 of 12 large ones outlast the run, longest 36 | a third of all under 4 min, pulses about 15 min apart (25 m solver, trade wind) [5] | none: shapes only drift | plumes 10 to 20 min, groups longer |

What this does to the light: extinction goes with water^(2/3), so the lowest 300 m become 1.5 times as dense, 1 km stays, 2 km loses 38%. That aims at two open faults of `clouds`: too little contrast between bases and tops, and tops that clip to white. Both are guesses until somebody renders it.

**What speaks against the switches.** Both together raise the mean optical depth over a 20 km box from 3.01 to 3.83 (lowest 300 m from 0.51 to 0.87, above 1 km from 0.53 to 0.47); the share of light lost goes from 0.081 to 0.086. Our clouds are already deeper than the solver's, and `agree-clouds` finds the near form 3.5 times deeper than the far one, so this widens a known gap between near and far. The water by height is right, the solid body under it is not. Turn the law on together with a rougher body, not before.

Our column is from `examples/cu_block.rs` on `fu-clouds` 86822bc9: one uniform weather column, cover 0.2, 20 x 20 km, 40 m cells and footprint, six clouds. Puffs under about 160 m fade at that footprint; the solver does not resolve them either.

## Who solves which half

| Part | `clouds` | `clouds-b2` | `clouds-b3` | `scout-clouds` | Keep |
|---|---|---|---|---|---|
| Where clouds stand | 8 + 4 km octaves, threshold from the weather data, ridge term | same octaves as moisture of a group | 9 cells of a cube face; a 5 km gap at face edges (reviewer 3) | balls with a power law of radii | `clouds`; the only one tied to weather data and ridges |
| Body | dome, 460 m puffs. Verdict: "better in body" | sum of plumes, then a threshold | real solver shapes, 12 clouds x 8 ages, 11 to 14 MB | domes per ball, crumbs at low sun | `clouds`' body tonight. b2's sum can make body plus column by its form, but lost 2 of 3 newer reviews (below) |
| Underside | lifts up to 420 m | one smooth height field, tens of metres. Verdict: "one flat, evenly dark base" | from the solver | as `clouds` | b2's; in `clouds` the 80 m bound |
| Water by height | rises without end | same line, same fault | from the solver | as `clouds` | the tanh law, in both |
| Life | none | 18 to 43 min | 16 min | none | b2's clock with shorter lives |
| Light | hand-made factors | same | same | three fitted terms, error .35 to .56 against .42 to 1.17 on a path tracer | `shade-truth`'s two functions first (they conserve energy), then test the fit again |
| Cost | 2.7 to 3.1 ms march (perf, L40S) | 16 plume tests a sample, not timed | up to 9 cells x 2 volume taps, not timed | +0.25 to +0.7 ms (4090, shared) | |

Shared by all four: weather snapshot, `cl_layer_sigma` as the one entry, drift by the layer wind, lean with shear, full-resolution history.

**Combined version, an aim and not a build:** group placement, ridges, cover table and, until plumes win, the body of `clouds`; the flat shared base of `clouds-b2`; the water law and the shorter lives from the solver; light from `shade-truth`. `clouds-b3` stays a reference tool: run it for other soundings, read the numbers, ship no file.

**Blind verdicts so far.** b2 against `clouds`, clouds-b2-981839974: b2, moderate; "best next step is the volume of B [`clouds`] on the bases of A [b2]". `clouds` 13 against the base: new at low sun and at the owner pose (981786865 went to the old one, narrowly). b3 has no verdict yet.

**The newest b2 result weakens it.** `clouds-b2` ca699fcf (trial t3 in its log) against the newer puffs: old clearly at the owner pose ("flat stacks with grey ovals"), old very clearly looking up (dark ovals and net lines on the base), new by a small margin at low sun ("flat dark shared bases"). Its cover also comes out 28 to 29% too large at 0.3 and 0.6. What it wins with, twice, is the base, not the body.

## Limits of the solver run

- **The lid is too low.** Its damping starts 1,600 m over the cloud base and the median large cloud tops out at 2,040 m. Heights over 1.4 km and the shape of the top fifth are not to be trusted. `clouds-b3` should add 40 levels before it cuts more clouds.
- One afternoon, one 10 km box, about nine clouds a frame, moisture raised by hand to lower the base. Spacing, size and life have few independent samples.
- It is wetter aloft than aircraft: mean .66 g/m3 at 1.5 km against a peak of about .37 from [1]. The law stands between them.
- Cells of 40 m resolve nothing under about 200 m: no edge, no small puffs.
- The published life numbers are from 25 m cells over a warm ocean.

## The air

| Part | `air-distance` (ADR 0301) | `haze-b2` (ADR 0184) | `scout-haze` | Keep |
|---|---|---|---|---|
| Column | AOD .050, unchanged | same | right as it is; gives monthly medians .027 to .079 | same |
| Haze at the ground at AOD .05, 1/Mm | 10.7 (was 19.6) | test asks 9 to 13 in the afternoon | 9.3 to 9.6 measured | both pass |
| By height | stirred to 3 km, fixed | stirred layer by month and hour, 0.12 to 3.2 km, denser at its humid top | effective height 4.6 km at .04, 6.1 at .06 | 0301 as the still state, haze-b2's layer on top |
| Hour and season | none | yes, from reanalysis | winter layer 560 m, measured | haze-b2; `air-inversion` for the winter pool |
| Photo days | needs AOD .056 / .113 / .174 | same trap | 12 / 24 / 37 1/Mm at the ground | set by ground haze, own commit (lead 3) |

They fit together: haze-b2 already takes its free air from the 3 km preset. Order: `air-distance`, then `haze-b2`, then `air-smoke` (a second aerosol beside the clear air), then `air-wet`'s factor on the column. All four edit `params.rs`. Blind verdicts for haze-b2 against the old profile: new, by a small margin, three times (981833556, 981835133, 981845567), one tie (981845572). The later round on far mountains and low sun gave one old, one new, two ties (981848511, 521, 527, 531): there the hourly layer is hardly seen.
Clouds and air meet in one number: haze-b2's afternoon layer is about 3.2 km deep in June, the usual cloud base stands 3.0 km over the valley [2]. The two agree, so one mixed-layer height could drive both. Not built.

## Built here

Branch `swarm/port-clouds-2`, on top of `fu-clouds` 86822bc9. Two switches in `clouds`' own form, both off by default. By reading, the density without them is the same formula as before; no picture was compared.
- `STW_CLOUDS_WATER=1`: `cumulus_water` in density.rs, `cl_cumulus_water` in clouds_common.slang, parameter word 14.
- `STW_CLOUDS_BASE=1`: bound of the underside, parameter word 13. `clouds-b2` uses word 13 for its own switch, `clouds-b3` uses 13 and 14: give one side new words when they meet.

Ran on pod 2: unit tests 21 of 21, coverage, determinism, kernel freshness. CPU to GPU parity on the RTX PRO 4500: at most 0.09% of the peak in all six synthetic cases, the two with both switches included; the real-weather cases did not run (the shared card was out of memory). `shear.rs` `cirrus_keeps_its_optical_depth_with_distance` fails at cover 0.1 and 6 g/m2 (0.0061 near, 0.0074 at 4 km): that is `fu-clouds`' cirrus code, which these commits do not touch.

A test that would prove the water law wrong: a blind pair at the owner pose and at low sun where the bases get heavier but the tops look greyer, or `shade-truth`'s path tracer (`examples/sky_truth.rs`) moving further from its reference.

## Sources

1. Warner 1955, The water content of cumuliform cloud, Tellus 7, 449: https://tellusjournal.org/articles/3817/files/659399a67c3d4.pdf (text read; the ratio is of the peak water of each cloud, 25 clouds)
2. `wasatch-summer-clouds.md`, scout-cloudstats (Sentinel-2, nine cumulus scenes at 12:20; photos from Virginia and elsewhere)
3. Berg et al. 2006, via [2]
4. Blyth, Lasher-Trapp and Cooper, via [2]
5. Dawe and Austin 2012, Atmos. Chem. Phys. 12, 1101: https://acp.copernicus.org/articles/12/1101/2012/ (text read)
