# Independent check of the landform generators (check-forms)

**Read this first: half of the rule below is not valid.** Real lidar relief from other windows of the same landform, laid on the same
coarse surface in the generator's place, does not pass this judge either. So "does not beat noise" and "fails" say little about a form.
Do not quote the results table without this one. (Ran 2026-12-25 on pod 8, lower score is better, 8 test windows, 8 real windows per form.)

| form | score: real relief | noise | generator (1 seed) | real relief beats noise | real windows inside all four margins |
|---|---|---|---|---|---|
| moraines | 0.87 | 0.80 | 0.72 | 2 of 8 | 4 of 8 |
| ribs | 1.19 | 1.25 | 1.37 | 5 of 8 | 4 of 8 |
| fans | 1.48 | 1.43 | 1.62 | 1 of 8 | 1 of 8 |
| taluscones | 1.07 | 0.90 | 1.22 | 0 of 8 | 2 of 8 |
| chutes | 0.90 | 0.99 | 1.53 | 6 of 8 | 1 of 8 |
| debrisflows | 0.91 | 0.81 | 1.38 | 2 of 8 | 4 of 8 |
| cirques 54cd89513 | 0.99 | 0.96 | 1.67 | 2 of 8 | 0 of 8 |

- Score of a form against the score of real relief is the fair reading. It was added after the results were seen.
- Why noise does well: it has the median roughness of eight windows, always a middling guess. A real window is itself and may be far off.
- The control is a little unfair to real relief: it is turned by quarter turns only, up to 45 degrees off the fall.
- Windows are where the form's own weight(s) puts it, so a miss can belong to the weight and not to the generator. Not separated here.
- Each last column entry is one real window used for all eight places, so natural spread alone leaves the margins about half the time or more.

The method and margins below were written before the first generator was run. Code: `layers/terrain/tools/check_forms.{sh,rs,py}`.

## Method
- **Places.** The lane's own `weight(s)` says where its landform belongs, so that is where it is judged. `Site` comes from
  form-place's own functions and geologic map (6c77f469c) on 16 m means of the lidar. Candidates are 128 m windows on
  the 32 m grid, inside a `test` 1 km square, with weight over 0.5 on at least half of the window (15 % for line forms:
  crests, creeks, faults), over 1,650 m in the 3DEP tiles (below that: streets and houses), no holes. A seeded shuffle
  (numpy `default_rng(20261225)`) of places, the same order for every form, is walked until 8 fit (12 were planned; cut before any
  result, for lack of processor time), at most one per 1 km square. No window is swapped after a look.
- **Surfaces.** Coarse: smooth surface with the lidar's 32 m cell means. Generator: coarse + `raw`, 2 x 2 samples per metre, mean
  taken out per 32 m cell the way form-sum does it, 1 seed (cut from 3 before any result: no processor time). Noise: coarse + isotropic Gaussian noise, one amplitude per octave,
  equal to the median of 8 `fit` windows of the same landform, 1 seed. The noise never sees a test window.
- **Numbers**, only where weight is over 0.5, at 1 m:
  1. slope quantiles 25, 50, 75, 90 %, degrees;
  2. octave relief after the same coarse surface is taken off: blocks of 1, 2, 4, 8 m (wavelengths 2 to 32 m);
  3. curvature along the fall over curvature across it (RMS of second differences) at 2, 4, 8 m;
  4. tails of the curvature across the fall at 4 m (1 % and 99 % over RMS; 2.33 for plain noise): creases and ribs.

## Margins, fixed before looking
Medians over the windows, generator against lidar: slope mean error 2.5 degrees; octaves mean |log2| 0.5 (factor 1.41);
curvature ratio mean |log2| 0.3 (factor 1.23); tails 0.5. **Pass** = all four, and it beats noise.
Score of a window = mean of the four errors, each over its margin and cut at 4 (coarse has no tails: mean of three; an empty
octave counts as 3). **Beats noise** = lower median score and lower score in at least 6 of 8 windows (75 %).
Reasons: 2.5 degrees is a visible change of shading; factor 1.41 is the spread inside one landform; 1.23 is half way from no
direction to the gully lanes' anisotropy (estimate).

## Results (01:13, one seed)
Every form beats the coarse surface alone (1.8 to 2.4). None met both halves of the rule; see the top for why the noise half is void.

| form | commit | wins against noise | slope error, degrees (2.5) | octaves, abs log2 (0.5) | along/across, abs log2 (0.3) | tails (0.5) | generator against lidar, medians |
|---|---|---|---|---|---|---|---|
| moraines | b27c5ad8b | 5 of 8 | 0.35 | 0.16 | 0.21 | 0.06 | inside all margins |
| ribs | 33ecc6a99 | 5 of 8 | 1.58 | 0.24 | 0.28 | 0.25 | inside all margins; relief 10 to 21 % low |
| fans | a3e77ced6 | 3 of 8 | 0.45 | **0.73** | **1.26** | 0.18 | relief 0.56 to 0.64; along/across 0.29 0.40 0.62, lidar 0.94 0.94 1.12 |
| taluscones | 7d9652fc4 | 1 of 8 | 0.62 | **0.85** | **0.54** | **0.53** | relief 0.53 to 0.59; along/across 0.78 0.62 0.60, lidar 1.12 0.95 0.83 |
| chutes | 0fe8ef44d | 1 of 8 | 1.04 | **0.95** | **0.72** | 0.15 | relief 0.48 to 0.58; along/across 0.41 0.41 0.53, lidar 0.86 0.74 0.63 |
| debrisflows | ebed86b3d | 4 of 8 | 1.81 | 0.40 | **0.40** | 0.15 | relief 1.4 at 1 to 4 m, 0.93 at 8 m; along/across 0.60 0.58 0.61, lidar 0.86 0.77 0.74 |
| cirques, old | 54cd89513 | 1 of 8 | **2.67** | **0.89** | **0.46** | 0.30 | relief 1.8 to 2.1 |
| cirques, final | 4e711adad | 1 of 8 | 1.26 | 0.14 | **0.40** | **0.61** | relief 1.13 1.17 1.03 1.10; score 1.57 (old 1.67, real relief 0.99) |

The cirque difference was the version: both ran on the same 8 windows. Its medians now fit; single windows are still far off, as the lane says.

Not scored: gullies, ledges, slabs, benches, scree, creep, rivers and all others. Not scored is not passed.

## Noise per landform (for form-sum)
RMS relief in m of blocks of 1, 2, 4, 8 m (wavelengths 2 to 32 m). Lidar: median of the 8 test windows. Noise: as measured on the test windows,
its strength is the median of the 8 fit windows. By landform, not by kind of ground: that split was not made.

| form | noise | lidar, test |
|---|---|---|
| moraines | 0.087 0.152 0.252 0.324 | 0.090 0.153 0.242 0.368 |
| ribs | 0.503 0.850 1.421 1.836 | 0.453 0.794 1.319 1.785 |
| fans | 0.066 0.118 0.210 0.276 | 0.048 0.081 0.127 0.180 |
| taluscones | 0.080 0.145 0.258 0.339 | 0.135 0.232 0.378 0.563 |
| chutes | 0.095 0.169 0.292 0.376 | 0.118 0.204 0.330 0.446 |
| debrisflows | 0.088 0.159 0.282 0.377 | 0.082 0.145 0.223 0.345 |
| cirques | 0.103 0.182 0.315 0.409 | 0.093 0.161 0.265 0.378 |

## Proposed check for tomorrow (trial on real relief and noise only, no generator; `check_forms_measures.py`)
256 m windows round the places drawn above, 46 fit and 41 test, relief finer than the 32 m means. `iso`: isotropic noise with the window's own
octaves. `phase`: the window's own spectrum and direction, random phases. `patch`: `iso` times a smooth random strength, the cheap cheat.
Which side real relief is on was read from the fit windows; the numbers are from the test windows.

| measure (smoothed at 4 m) | real / iso / phase, median | real above its own iso / phase, share of windows | inside the 10 to 90 % band of real fit windows: real / iso / phase / patch |
|---|---|---|---|
| longest connected hollow, share of all hollow ground (the most hollow tenth) | 0.197 / 0.028 / 0.062 | 100 % / 100 % | 85 % / 0 / 20 % / 10 % |
| grain: local agreement of direction over 24 m | 0.424 / 0.152 / 0.316 | 100 % / 93 % | 76 % / 0 / 32 % / 0 |
| both together | | | **66 % / 0 / 7 % / 0** |
| creases: fourth moment of the bending | 7.1 / 3.0 / 3.0 | 100 % / 100 % | 66 % / 0 / 0 / 80 % |
| patchiness of the roughness | 0.46 / 0.14 / 0.19 | 100 % / 100 % | 68 % / 0 / 0 / 95 % |

- **Use the longest hollow and the grain.** Bands on 4 m: 0.096 to 0.294 and 0.342 to 0.587.
- **Do not use creases or patchiness alone:** noise with uneven strength passes them more often than real relief does.
- Skewness and pits do not separate well enough (56 to 83 %).
- **Rule:** share of a form's windows inside both bands, beside the shares of real relief (66 %) and noise (0 to 7 %). Judge a form by where
  it lies between them, never by one window. Keep slope quantiles and octaves as a separate check of strength.
- **Before use:** bands per landform (here all seven are mixed), more windows, and the same control again on real relief that was not used for the bands.
- **Limits:** the windows are places where the seven weights are high, some within one landform twice. A 256 m window can reach into a neighbouring
  1 km square, so fit and test are not perfectly apart. Roads and lidar interpolation were not removed and could raise creases and lines.

## What the lanes left out or saw (read in their notes and code, not measured by me)
- ledges, taluscones: test numbers were seen while tuning; both say so. ledges widened a margin from 0.15 to 0.21 at 3 of 8 correlations and marks it.
- moraines: six failed test windows were moved into the fit, then four new ones were drawn. Said openly.
- slabs: fails its own held-out test at 4, 8 and 16 m and keeps it failing.
- fans: six windows left out for roads or tracks, listed.
- Not checked: whether constants were fitted on test windows anywhere else, and weight apart from raw for fans, taluscones and chutes.
