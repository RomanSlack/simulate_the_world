# 05: Roughness spectrum of Wasatch terrain (terrain-0007)

Measured 2026-12-10 by claude-agent-data. Code and raw numbers: [pipeline/studies/roughness/](../../pipeline/studies/roughness/) (`select_windows.py`, `roughness.py`, `results.json`, `windows.json`). Charts: `gallery/2026-12-10/150-data-roughness-spectra.png`, `150-data-slope-vs-resolution.png`. Data stays under `$STW_DATA` (`raw/ugrc_wasatch_2013_0p5m/`, 159 MB of 1 km windows, fetched by HTTP range reads without login).

## TL;DR

- **Steep Wasatch terrain is one power law from 1 m to 256 m:** radially averaged 2D PSD slope beta = 3.96 +- 0.29 (1-4 m), 4.17 +- 0.23 (4-32 m), 4.18 +- 0.29 (32-256 m). beta = 4 means Hurst exponent H = (beta - 2)/2 = 1: RMS height per octave doubles with each doubling of wavelength (0.047, 0.098, 0.20, 0.43, 0.92, 1.8, 3.7 m from 1-2 m to 64-128 m) and **the slope distribution does not change with resolution** (median 35.0 deg at 0.5 m, 34.1 deg at 32 m). Alpine (Twin Peaks, 1 m only) is the same: beta 4.06 +- 0.11 at 4-32 m, median slope 36 deg at every scale.
- **Low-relief classes are not one power law.** Their spectra flatten at short wavelengths: alluvial fan beta 3.09 (1-4 m) vs 4.04 (4-32 m), foothill 3.61 vs 4.17, valley floor 2.16 vs 3.28. For the valley floor this is mostly the lidar's own noise: its 1-2 m octave carries 1.0 cm RMS, about what 1.3 cm of white noise would give, and the curve runs into the 2 cm white-noise level in the chart.
- **A fixed fractal slope extrapolated from data fails the new metric**, and a measured class table passes it. `terrain/spectrum_slope_err` (downsample to 4 m, refine to 0.5 m, compare the 1-4 m slope): cubic only 3.8 to 5.4; power law extrapolated from the 4 m data's own 8-64 m band 0.40 (steep) to 1.50 (valley); measured class table, leave-one-out, 0.08 to 0.36.
- **1 m products are not 1 m of roughness.** The same 2013 collection as 0.5 m vs as the USGS 1 m product: 2-4 m RMS 0.174 m vs 0.123 m (-30%), beta(2-8 m) 4.47 vs 5.30. Trust a DEM's spectrum only down to about 4 posts.
- **Below 0.5 m: no data, and the data near 0.5 m is already instrument-limited on gentle ground.** One slope (beta near 4) is a plausible extrapolation for steep rock and talus for about one decade; for fans and valley floor the measured short end is noise and vegetation, so sub-metre roughness there must be judged against photographs (or close-range photogrammetry), not extrapolated.

## Method

**Windows.** 1 km x 1 km, UTM 12N km-aligned, chosen automatically (`select_windows.py`) so that they are reproducible and not cherry-picked:

- inside the UGS/UGRC 2013-2014 Wasatch Front 0.5 m bare-earth lidar (OpenTopography VRT, 2 km source tiles), with less than 1% nodata;
- natural present land cover by ESA WorldCover 2021: 0% built-up, 0% cropland, at least 97% tree/shrub/grass/bare/moss;
- class by Copernicus 30 m median slope and median height over the cell: valley floor < 2 deg and < 1,450 m; alluvial fan 2-8 deg, 1,350-1,800 m; foothill 12-22 deg, 1,500-2,300 m; steep mountain > 30 deg, 1,800-3,000 m; alpine > 20 deg and >= 3,000 m;
- four per class, spread through the candidate list (candidates: valley floor 6, fan 7, foothill 75, steep 90, alpine 0).

The 0.5 m collection has no alpine coverage, so alpine uses four 1 km windows at Broads Fork Twin Peaks from the 3DEP 1 m 2020 QL1 tile x43y450 (median heights 2,941 to 3,173 m).

**Spectrum.** Remove the best-fit plane, apply a 2D Hann window, FFT, P = |F|^2 dx^2 / (N^2 mean(w^2)) so that the sum of P dk^2 is the variance; radially average in 1/6-octave bins of |k| (cycles/m), dropping the two lowest bins. beta is a least-squares fit of log P against log k in each band. Per-octave RMS height sums P over the annulus of that octave. Uncertainty is the standard deviation across the four windows of a class (fit errors are much smaller). Long wavelengths: Copernicus GLO-30 resampled to a 30 m UTM grid over 3.84 km around each window.

**Slope vs resolution.** Block-average the window by 1, 2, 4, ... and take slope from central differences at each spacing. Copernicus slope over the same 1 km footprint for comparison.

## Results

### Spectral slope beta (P ~ k^-beta), mean +- std over 4 windows

| Class | 1-4 m | 4-32 m | 32-256 m | Copernicus 256-1000 m |
|---|---|---|---|---|
| valley floor (1,370-1,403 m, Utah Lake margin flats) | 2.16 +- 0.07 | 3.28 +- 0.34 | 2.91 +- 0.63 | 3.05 +- 0.61 |
| alluvial fan | 3.09 +- 0.08 | 4.04 +- 0.22 | 3.37 +- 0.61 | 3.09 +- 0.50 |
| foothill | 3.61 +- 0.31 | 4.17 +- 0.57 | 5.16 +- 0.43 | 3.41 +- 1.12 |
| steep mountain | 3.96 +- 0.29 | 4.17 +- 0.23 | 4.18 +- 0.29 | 3.76 +- 0.40 |
| alpine (1 m) | n/a | 4.06 +- 0.11 | 3.91 +- 0.24 | 4.79 +- 0.27 |

Copernicus's own 90-256 m band is steeper than the lidar's (e.g. fans 5.20 vs 3.37): a 30 m DSM has lost most of its power below about 250 m. Use it for long wavelengths only.

### RMS height per octave (m), geometric mean over 4 windows

| Class | 1-2 m | 2-4 m | 4-8 m | 8-16 m | 16-32 m | 32-64 m | 64-128 m | 128-256 m |
|---|---|---|---|---|---|---|---|---|
| valley floor | 0.010 | 0.011 | 0.013 | 0.019 | 0.031 | 0.052 | 0.070 | 0.100 |
| alluvial fan | 0.013 | 0.020 | 0.046 | 0.093 | 0.18 | 0.32 | 0.45 | 0.93 |
| foothill | 0.018 | 0.034 | 0.064 | 0.13 | 0.30 | 0.77 | 2.3 | 7.6 |
| steep mountain | 0.047 | 0.098 | 0.20 | 0.43 | 0.92 | 1.8 | 3.7 | 9.8 |
| alpine (1 m) | n/a | 0.10 (underestimated, see 1 m note) | 0.30 | 0.62 | 1.2 | 2.5 | 4.7 | 9.7 |

Window-to-window spread is large in steep terrain (std 0.045 m on 0.047 m at 1-2 m): a class constant is a weak predictor of amplitude there, and the conditioning on the data's own coarser octaves matters (see the metric).

### Slope distribution vs resolution (median / p90, degrees)

| Class | 0.5 m | 2 m | 8 m | 32 m | Copernicus 30 m median |
|---|---|---|---|---|---|
| valley floor | 1.8 / 3.6 | 0.7 / 1.6 | 0.5 / 1.2 | 0.5 / 1.0 | 0.6 |
| alluvial fan | 8.2 / 18.4 | 7.7 / 17.3 | 7.4 / 15.6 | 7.1 / 13.1 | 7.1 |
| foothill | 22.0 / 32.8 | 21.7 / 31.8 | 21.1 / 31.0 | 18.9 / 28.4 | 19.0 |
| steep mountain | 35.0 / 48.4 | 35.1 / 47.4 | 35.1 / 45.9 | 34.1 / 42.0 | 33.3 |
| alpine (1 m at left) | 36.1 / 54.2 | 36.2 / 53.4 | 36.4 / 50.8 | 35.6 / 46.8 | 35.2 |

Medians barely move from 32 m to 0.5 m except on the valley floor (noise). The tails do: the 90th percentile gains 6 to 7 deg in steep and alpine terrain between 32 m and 1 m. A refinement that keeps the median but not the tail will look too soft on ridges and cliffs.

### Cross-check: same ground, three products

Steep window E 433-434 km, N 4499-4500 km (tile x43y450, tree cover 37%):

| Product | beta 2-8 m | beta 4-32 m | RMS 2-4 m | RMS 4-8 m |
|---|---|---|---|---|
| UGS 2013-2014, 0.5 m | 4.47 | 4.02 | 0.174 m | 0.409 m |
| USGS 3DEP 1 m from the same 2013 collection | 5.30 | 4.20 | 0.123 m | 0.370 m |
| 3DEP 2020 QL1 | no coverage of this window | | | |

## The validation metric: `terrain/spectrum_slope_err`

Defined as the task asked, and runnable now (`roughness.py`, about 2 minutes for all windows):

1. Take a 1 km window of real 0.5 m lidar from a class's validation set.
2. Block-average it to 4 m.
3. Refine back to 0.5 m with the candidate generator (the engine's procedural octaves, run offline).
4. `terrain/spectrum_slope_err` = |beta(1-4 m) of the refined field - beta(1-4 m) of the real 0.5 m field|, averaged over the class's windows. Companion `terrain/spectrum_amp_err_db` = mean |20 log10(RMS_refined(1-4 m) / RMS_real(1-4 m))|.

**Targets from the measured uncertainty:** spectrum_slope_err <= 0.3 (the largest window-to-window std of beta(1-4 m) among the classes, 0.31) and amp_err <= 3 dB. Valley floor is reported but not gated below 4 m, because its 1-4 m band is noise-limited.

| Refiner | valley floor | alluvial fan | foothill | steep mountain |
|---|---|---|---|---|
| cubic B-spline only (no octaves) | 5.43 / 46.1 dB | 4.68 / 37.1 dB | 4.34 / 38.7 dB | 3.84 / 37.2 dB |
| fBm with the power law fitted to the 4 m data's own 8-64 m band | 1.50 / 8.8 dB | 0.99 / 2.7 dB | 1.23 / 7.7 dB | 0.40 / 2.8 dB |
| fBm with the measured class spectrum (leave-one-out) | 0.08 / 0.2 dB | 0.08 / 0.4 dB | 0.36 / 1.9 dB | 0.28 / 4.9 dB |

Reading: the class table wins on slope everywhere, but in steep terrain the data's own amplitude (row 2) beats the class amplitude (row 3): 2.8 vs 4.9 dB. The obvious next candidate is **class slope, amplitude anchored to the data's own finest resolved octave**. The baselines use Gaussian random fields; the engine's lattice noise must be measured the same way before it can claim these numbers.

## Does one slope extrapolate below 0.5 m?

- **Steep and alpine:** beta stays at 3.9 to 4.2 from 1 m to 256 m, so extending beta = 4 one more decade (to about 5 cm) is the least surprising choice. But below roughly 0.5 m a slope is made of discrete clasts (talus blocks, cobbles, outcrop joints), which is `terrain-micro`'s object world, not a Gaussian field. The continuous spectrum should hand over to objects there.
- **Fans, foothills, valley floor:** the measured 1-4 m band is already a mix of real microrelief (shrub mounds, rills, cobbles) and lidar noise and canopy interpolation. More trees steepen it (steep windows with 95-97% tree cover: beta(1-4 m) 4.0 to 4.2; with 41%: 3.5), which is the DTM interpolating under canopy, not geology. **This range must be judged against photographs**, ideally close-range photogrammetry of reference sites in `bench/references/`, not extrapolated.

## Limits and contradictions

- Classes are **proxies** (slope, height, present land cover), not geomorphic mapping. The "valley floor" sample is Utah Lake margin flats at 1,370 m, because the Salt Lake Valley floor inside the 0.5 m coverage is entirely developed (zero natural candidates). Dirt tracks and fence lines are visible in two of the four valley windows.
- The task file lists "benches" and "alpine talus" as classes. Bonneville benches did not come out of the slope/height rule as a separate class (they fall into fan or foothill), and talus is not separable from the steep class without a geologic or land-cover map. Follow-up: `data-pipeline-0008` classifies with better inputs.
- The 0.5 m collection is 2013-2014; its license is not stated on the UGRC page (UNVERIFIED). The `open` build profile must not ship anything derived from it until checked; the 3DEP 1 m version of the same collection is public domain, but loses 30% of its 2-4 m amplitude.
- 1 km windows with plane removal make bands above about 250 m less reliable; the 128-256 m octave and the 32-256 m slope carry larger spreads for that reason.
