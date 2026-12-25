# Independent check of the landform generators (check-forms)

Written before the first generator was run. Code: `layers/terrain/tools/check_forms.{sh,rs,py}`.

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
