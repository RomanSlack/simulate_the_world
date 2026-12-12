# Cloud references (`bench/refs/public/clouds`)

Ground truth for the clouds layer's physics and lighting metrics (`clouds.slab_reflectance_err`, `clouds.flip_vs_pathtraced`, `clouds.ground_irradiance_err`) and for choosing the multiple-scattering model that replaces the octave model S9 rejected (clouds-0008). Tasks: clouds-0002 (slabs, Mie) and clouds-0003 (Mitsuba cumulus). Generated offline; libRadtran (GPL) and Mitsuba 3 run as external programs and are never linked.

| File | What | Size |
|---|---|---|
| `slab_disort.json` | libRadtran DISORT slab tables, every case, 41 wavelengths | 1.69 MB |
| `slab_disort_rgb.csv` | the same at 680 / 550 / 440 nm, one row per (case, quantity, direction): the file a fitting script reads | 0.31 MB |
| `mie_phase.json` | Mie phase functions at 0.1 deg (3 radii x 3 wavelengths), Jendersie and d'Eon parameters and fit errors, libRadtran g, ssa, extinction at 41 wavelengths | 0.19 MB |
| `mc_crosscheck.json` | independent CPU Monte Carlo vs DISORT | 0.05 MB |
| `cumulus_box_manifest.json` | Mitsuba cumulus-box renders: volume hash, cameras, EXR paths and checksums, render times, noise per view, ground irradiance; rewritten after every render tier (`complete_tier`) | 0.02 MB |
| `cumulus_box_lum_vs_tau.csv` | per view: pixel luminance (mean, p10, p50, p90) binned by line-of-sight cloud optical depth, from the reference mean | 0.01 MB |

Large outputs (EXRs, the `.vol` grid, Mie netCDF tables, raw uvspec runs) live under `$STW_DATA` (default `/data/stw`): `bench-refs/clouds/` (renders and volume) and `refs/clouds/` (work files). Regenerate everything with:

```sh
PY=/data/stw/.venv/bin/python   # numpy, scipy, numba, netCDF4, mitsuba 3.9.1, flip-evaluator
T=layers/clouds/tools/reference
$PY $T/slab_ref.py all          # mie, phase, run, mc, assemble, plot (CPU; resumable)
$PY $T/cumulus_ref.py export    # cargo build of layers/clouds/tools/cumulus-export, writes the .vol
$PY $T/cumulus_ref.py sky       # libRadtran clear-sky sun and sky for the Mitsuba emitters
$T/render_remote.sh             # Mitsuba passes in tiers on the rented L40S pod (tools/remote), one gpu-lock call per chunk of at most 5 min; masks and finish per tier here
$T/render_all.sh                # the same on the local GPU, only when it is idle (not used: the owner's PC stays light by day)
```

## What a replacement multiple-scattering model must match (for clouds-0008)

S9 found the spec's octave model 85 to 94% too dark in thick cloud. These are the quantities to fit and test a replacement against, in order of importance:

1. **Energy partition of a slab** (`R_flux`, `T_dir + T_dif` in `slab_disort_rgb.csv`): tau 1 to 128, sun zenith 0, 30, 60 deg. Absorption is negligible (R + T = 0.9998 at tau 128), so a model that loses energy in thick cloud is wrong by construction. Two-stream R = (1 - g) tau / (2 + (1 - g) tau) is within 3% of DISORT for an overhead sun at tau >= 10, but 23 to 57% off for sun zenith 60 deg at tau <= 16 and for tau 1: a sanity bound, not the target.
2. **Radiance leaving the slab** (`L_reflected`, `L_transmitted`, radiance / F0 in 1/sr; BRF = pi L / mu0): view zenith 0 to 75 deg, relative azimuth 0 to 180 deg, with the single-scattering angle of every entry in `scat_angle_deg`. `clouds.slab_reflectance_err` uses nadir and 60 deg, tau 1, 4, 16, 64, sun 0 and 60, r_eff 10 um, 3 wavelengths; the extra taus (10, 32, 100, 128), sun 30 and the other angles are there to fit and to check the angular shape (glory at 180 deg, cloudbow near 140 deg, the bright forward side in transmission). Apply the filtering rule under "Known DISORT failure" first.
3. **The 3D lighting of a real cumulus** (Mitsuba renders, `cumulus_box_manifest.json`): mean FLIP and luminance RMSE over cloud pixels per view, against the 4,096 spp mean; thresholds must sit above the reference noise listed per view.
4. **Light under the cloud** (ground irradiance maps at sun elevation 30 and 60 deg): `clouds.ground_irradiance_err`.

Grey is good enough for the fit: over 440 to 680 nm the flux reflectance of the r_eff 10 um slabs varies by at most 4.8% and nadir radiance by at most 7.5% (both at tau 1, where single scattering and its spectral phase dominate); for tau >= 10 both stay at or under 2.1%, and under 1% for tau >= 32. Fit at 550 nm, check at 440 and 680. Droplet size matters little for thick cloud (tau 64, sun 0: R = 0.836 / 0.833 / 0.830 for 8.5 / 10 / 11.8 um) but sets the phase function.

## Slab tables (clouds-0002)

**Solver:** libRadtran 2.0.6 `uvspec` (the install built by atmosphere-0002 under `/data/stw/tools/libradtran`, reused), DISORT, 32 streams, plane-parallel, delta-M with the Nakajima-Tanaka intensity correction computed from all Legendre moments (`disort_intcor moments`).

**Cloud:** homogeneous slab 2 to 3 km, liquid water, gamma size distribution alpha = 7 (effective variance 0.1, Hansen and Travis 1974's standard water cloud), r_eff 8.5, 10, 11.8 um (Han, Rossow and Lacis 1994 land and ocean means, and 10). Optical depth set at 550 nm, other wavelengths scaled by the Mie extinction. Pure cases: no Rayleigh, gases or aerosol, black ground.

**Atmosphere case:** r_eff 10, tau 16, sun zenith 60, with the atmosphere-0002 reference atmosphere (AFGL mid-latitude summer cut at the 1.3 km valley floor, Rayleigh, O3/NO2, ground albedo 0.3), in two variants: `gas` (no aerosol) and `aerosol` (plus OPAC continental clean, AOD 0.082). At 550 nm the cloud-top flux reflectance is 0.682 (pure slab), 0.673 (`gas`), 0.666 (`aerosol`); the diffuse flux at the cloud base rises from 0.318 to 0.365 / 0.360 because the 0.3 ground reflects light back up into the cloud. So the pure slab is the right test of the cloud model; the atmosphere and ground shift the cloud-top numbers by 1 to 2% and the base by 15%. The `aerosol` variant runs without intensity correction (see Deviations), so use its fluxes; its radiances differ from `gas` by up to 16% at backscatter, which is solver error, not aerosol.

**Mie:** libRadtran's `mie` (MIEV0, Wiscombe), `refrac water`, size distribution cut at 0.2 um and 5 r_eff, 4,000 Legendre moments, 380 to 780 nm every 10 nm. Single-scattering albedo 0.9999987 to 0.9999995 at 550 nm; g = 0.860 / 0.863 / 0.866; extinction 185.3 / 156.7 / 132.2 km^-1 per g m^-3.

**Phase tables (`mie_phase.json`):** an independent BHMIE (numba, in `slab_ref.py`) on the same distribution and refractive index, 0 to 180 deg every 0.1 deg (the forward peak is about 1.5 deg wide), at 440, 550, 680 nm for each radius. Agreement with libRadtran's MIEV0 at its 233 angles: median 0.4 to 0.7%, p95 2.3 to 3.3%, max 4.9%; g agrees to 0.001 (the 0.1 deg quadrature loses 0.1% of the normalisation). Jendersie and d'Eon 2023 (HG plus Draine) parameters per radius and wavelength, both their published closed-form fits at d = 2 r_eff and a refit to these tables:

| r_eff (550 nm) | published: g_hg, g_d, alpha, w_d | misplaced energy | refit: g_hg, g_d, alpha, w_d | misplaced energy |
|---|---|---|---|---|
| 8.5 um (g 0.859) | 0.9936, 0.586, 25.97, 0.4953 | 0.130 (g 0.873) | 0.9905, 0.5685, 17.88, 0.4875 | 0.077 (g 0.866) |
| 10.0 um (g 0.862) | 0.9946, 0.5938, 27.11, 0.4982 | 0.134 (g 0.875) | 0.9922, 0.5787, 18.48, 0.4896 | 0.082 (g 0.870) |
| 11.8 um (g 0.864) | 0.9955, 0.601, 28.22, 0.5006 | 0.139 (g 0.876) | 0.9935, 0.5882, 19.04, 0.4909 | 0.087 (g 0.873) |

"Misplaced energy" = 0.5 x integral of |p_fit - p_mie| over the sphere: the fraction of scattered light sent to the wrong angles. The published fit misplaces 13 to 14% at 550 nm, mostly in the shape of the forward peak and the cloudbow; it also overstates g by 0.012 to 0.014. A least-squares refit in log p halves that but no 4-parameter HG plus Draine reaches the glory. Whether the remaining error matters for images is what the Mitsuba views measure; for the slab metric, a model should be checked with the tabulated Mie phase and with its phase approximation, to separate phase error from multiple-scattering error.

**Cross-check (acceptance: tau 16, sun 0, within 2%):** an independent CPU Monte Carlo (`slab_ref.py mc`: analog transport in a plane-parallel slab, phase sampled from the same libRadtran phase function on a 0.001 deg grid, radiance by the local estimate at every collision, 64 batches for the standard error).

Acceptance case, r_eff 10 um, tau 16, sun zenith 0, 550 nm, 40 M photons (1,197 s on a shared 16-core CPU):

| Quantity | Monte Carlo (+- 1 sigma) | DISORT | MC - DISORT |
|---|---|---|---|
| Flux reflectance | 0.52998 +- 0.00007 | 0.52931 | +0.13% |
| Diffuse flux transmittance | 0.46999 +- 0.00007 | 0.47067 | -0.14% |
| Reflected radiance, 25 directions (view zenith 10 to 75 deg) | | | all within +-1.5%; rms 0.41% (noise 0.3 to 0.8%) |
| Reflected radiance, nadir (scattering angle 180 deg, glory) | 0.21235 +- 0.00057 | 0.21697 | -2.1% |
| Transmitted radiance, 25 directions (view zenith 10 to 75 deg) | | | all within +-1.5%; rms 0.64% (noise 0.3 to 1.0%) |
| Transmitted radiance, nadir up (scattering angle 0) | 0.21893 +- 0.00070 | 0.00501 | DISORT wrong, see below |

Fluxes agree to 0.14%, and 50 of the 52 radiances to 1.5%. The exact backscatter direction is 2.1% off (8 sigma): DISORT's intensity correction is least accurate at the glory, so treat the nadir reflected entries at sun zenith 0 as good to about 2%. The other three MC cases (`mc_crosscheck.json`, fewer photons, so noisier):

| Case (r_eff 10, 550 nm) | Photons | Flux R / T | Radiance rms diff (reflected / transmitted) | MC noise (median) | rms of diff / sigma |
|---|---|---|---|---|---|
| tau 16, sun 60 | 4 M | +0.07% / -0.16% | 1.6% / 2.2% | 1.1% / 1.5% | 1.4 / 1.2 |
| tau 64, sun 0 | 1 M | +0.10% / -0.51% | 2.5% / 6.1% | 1.9% / 4.4% | 1.0 / 1.2 |
| tau 1, sun 60 | 10 M | +0.30% / -0.04% | 2.0% / 1.7% | 1.5% / 1.1% | 2.0 / 1.1 |

These radiance differences are Monte Carlo noise (rms z near 1), except at exact backscatter, where DISORT is again higher than MC (sun 60, view 60, azimuth 180: 4.6% at tau 16, 7.6% at tau 1). The sun-60 cases have strongly azimuth-dependent radiance (reflected at view 60: 0.19 forward vs 0.15 backward), and MC matches DISORT per azimuth, which confirms the azimuth convention stated in the meta block.

**Known DISORT failure, and the filtering rule for fitting:** transmitted radiance in the exact forward direction (scattering angle 0: looking up at the sun through the cloud) is wrong for tau 4 to 16 (negative at tau 4 and 10 for some cases; 0.005 instead of MC's 0.219 at tau 16, sun 0), because DISORT's intensity correction subtracts two large numbers inside the forward peak. At tau 1 it is within 5% of MC (sun 60), and at tau >= 32 it agrees with its 10 deg neighbours and with MC (tau 64). **A fitting script should drop transmitted rows with `scat_angle_deg` < 1** (one row per case) and treat reflected rows with `scat_angle_deg` > 179 (exact backscatter, the glory) as good to 2% at tau 16 and 8% at tau 1. Everything else agrees with the Monte Carlo to its noise.

## Mitsuba cumulus-box (clouds-0003)

**Volume:** `layers/clouds/tools/cumulus-export` evaluates the density at every voxel centre of an 8 x 8 x 4 km box, 25 m voxels (320 x 320 x 160), and writes Mitsuba's `.vol` (float32, extinction in 1/m; the header's bounding box is in km, the scene unit). The box sits in the local east-north-up frame over S9's descent column (40.668 N, 111.660 W), 2 to 6 km above the ground, seed 0x5339. **The density is S9's CPU mirror** (`s9_density.rs`, a frozen copy of `spikes/s9-cloud-raymarch/src/noise.rs` at commit d643574): clouds-0005 (`stw-clouds`'s `cloud_density`) does not exist yet, and the point of these references is that S9 renders the same field. Re-export when clouds-0005 lands (the task says "never re-implement in Python", and nothing is). A 400 m smoothstep taper at the side walls keeps the box from cutting clouds with flat walls; the engine's bench scene must apply the same taper. Determinism: SHA-256 of the file `62dbb341fb6d0f23ad33c32c62048d72e8377a25f0ccbdcc6d95d29fbe57a791`, of the density quantised to 1e-4 /m `b0bf5226e75a6d9a3ac13151f6f4b59557d72547fe07f293c33b5cae79bbe156`; identical with 16 and 3 threads. Content: 6.85 M non-empty voxels, sigma_t up to 0.05 /m, 86% of columns with tau > 0.1, column tau median 59, p90 132, max 135: a thick cumulus mass, not scattered fair-weather cumuli, because S9's descent column is its densest.

**Finding for clouds-0005:** a third of the cloudy columns (29% of all columns) are still cloudy in the last layer below 5.4 km and end in a flat lid there, because S9's cumulus profile (`sqrt(coverage) * 1.1`) reaches above the column top and is clipped by the base-plus-thickness test. Real cumulus tops are rounded; the replacement density should keep the profile below the column top.

**Scene (units km):** `volpath`, max depth 20,000, Russian roulette off (with albedo 0.99999 a roulette at the default depth multiplies weights by 1/0.95 per bounce and explodes the variance); heterogeneous medium, `scale` 1000 (1/m to 1/km), albedo 0.99999, `tabphase` with 2^18 values uniform in cos(theta) from the r_eff 10 um, 550 nm Mie table (Mitsuba's +1 = forward, checked); Lambertian ground albedo 0.3, 400 x 400 km, and beyond it the envmap's lower hemisphere holds the radiance of the same clear-sky-lit ground, 0.3 (E_dir + E_dif) / pi (a 40,000 km plane reached the horizon but gave shadow-ray stripes; the rendered plane matches the analytic value to 1%); sun `directional` and sky `envmap` from libRadtran (atmosphere-0002 reference atmosphere, Kurucz solar, DISORT 16 streams pseudo-spherical): direct normal irradiance at 4 km above the ground, sky radiance dome at the ground, both converted to linear Rec.709 with the CIE 1931 observer. Sun elevation 35 deg, azimuth 240 deg (S9's). At 35 deg: direct normal Y = 164.9 W m^-2 (112,600 lux), zenith sky 1,872 cd/m^2. There is no air between objects: the bench scene compares clouds only, with aerial perspective off. The atmosphere layer's CPU functions do not exist yet (atmosphere-0003 is in progress), so libRadtran stands in, which is the better reference anyway; record: `libradtran`, not Bruneton.

**RGB, not spectral:** the slab tables above show these clouds grey to 2% at tau >= 10 across 440 to 680 nm, and Mitsuba's `tabphase` takes one phase function, so a spectral render would only change the sun and sky spectra, which RGB already carries. The colour effects RGB misses (cloudbow and glory colours, Mie at 440 vs 680 nm) are under 2% of a thick cloud's radiance and are available from the slab tables.

**Path depth:** 16 spp of three views at max depth 1,000 vs 20,000: 1,000 loses 0.07 to 0.15% of the image mean (descent 0.15%, side 0.07%, backlit 0.08%), and 20,000 costs no measurable extra time. 20,000 is used.

**Views** (960 x 540, vertical field of view 60 deg as S9; position and target in km, x east, y north, z up):

| View | S9 segment / task case | Camera (km; x east, y north, z up) | Noise, a vs b (spp per half): FLIP HDR / LDR, luminance RMSE over cloud pixels (state 2026-12-11, tier 3 paused) |
|---|---|---|---|
| `descent-sunbehind` | C, descent at 10 km; sun behind the camera | 12 km from the box centre toward the sun azimuth, 10 km up, looking at (0, 0, 4) | 2 x 2,048: 0.038 / 0.027, 43% (2 x 256: 0.059 / 0.038, 48%) |
| `side-sun` | side sun | 14 km out at sun azimuth + 90 deg, 4 km up, looking at (0, 0, 4) | 2 x 2,048: 0.031 / 0.021, 36% (2 x 256: 0.041 / 0.024, 37%) |
| `backlit` | silver lining | 12 km out opposite the sun, 2.5 km up, looking toward the sun 20 deg up | 2 x 2,048: 0.018 / 0.013, 35% (2 x 256: 0.025 / 0.016, 38%) |
| `valley-up` | F, valley floor; the task's "from below" | (0, -6, 0.0017), pitch 30 deg toward north | 2,048 + 1,216: 0.071 / 0.048, 38% (2 x 256: 0.084 / 0.050, 39%) |
| `inside` | D, inside the cumulus | (-1, 0, 3.5) inside sigma_t = 0.05 /m, looking east | 2 x 256: 0.210 / 0.131, 42% (above the FLIP 0.1 threshold: compare region means only) |

**Render order, and sharing the GPU.** Passes of 32 spp, in three tiers, each usable on its own (`finish` runs when a tier completes; `complete_tier` in the manifest says which):

| Tier | Jobs | spp per seed set (a, b) | Passes | Why |
|---|---|---|---|---|
| 1 | valley-up, backlit, descent-sunbehind; ground irradiance at sun elevation 60 | 256 views, 128 ground | 56 | the minimal set for clouds-0008: thick cloud seen from below (where S9's octave model was 85 to 94% too dark), the forward-scattering silver lining, the sunlit top, and light reaching the ground |
| 2 | side-sun, inside; ground irradiance at sun elevation 30 | 256, 128 | 40 | the other task views |
| 3 | every job continued to the clouds-0003 count | 2,048, 512 | 608 more | the literal 4,096 spp criterion; **paused part-way** (see below) |

The renders run on the rented NVIDIA L40S pod (`render_remote.sh`: chunks of at most 5 minutes, each its own `tools/gpu-lock --shared` call on the pod, a pass started only if it should end in time, yielding to a waiting timing run after the first pass, accumulators pulled back after every chunk; 16 to 21 s per pass). The first 26 passes (valley-up and backlit tier 1, part of descent) ran on the reference machine's GPU, so `render_seconds` mixes the two GPUs. The local loop (`render_all.sh`) uses only an idle GPU: it waits until nobody waits for or holds `tools/gpu-lock`, checks again before every pass and releases the lock at once if anyone queues, and never holds it longer than 200 s plus one pass (26 s per pass on an idle GPU). **Tier 3 is paused part-way** (approved by the owner 2026-12-11, then paused for a session reset; one earlier stop when the pod's /workspace filled up). Done: descent-sunbehind, side-sun and backlit at 2 x 2,048 spp, valley-up at 2,048 + 1,216. Left: 186 passes (valley-up b 26 at about 43 s, inside 112 at 100 to 250 s, ground 48 at about 18 s), about 3.5 to 8.5 L40S hours. `complete_tier` stays 2 until all of tier 3 is done; `spp_per_set` in the manifest gives the real count per half. Resume from the saved accumulators (pod and `$STW_DATA/refs/clouds/cumulus/acc/` are identical) with `STW_MAX_TIER=3 setsid nohup nice -n 19 bash layers/clouds/tools/reference/render_remote.sh &` from the repo root; it passes the cap to the pod.

The published reference is `<view>_mean.exr`, with the spp in `spp_per_set` (now 4,096 for three views, 3,264 for valley-up, 512 for inside, 256 for ground; 4,096 for all once tier 3 finishes). `a` and `b` are independent renders (2,048 spp each at tier 3) (seeds 1,000,000+ and 2,000,000+); their FLIP is the noise floor any `clouds.flip_vs_pathtraced` threshold must sit above (the mean itself has about half that rms noise). The task asked for 4,096 spp renders and a noise estimate from two independent renders; two 4,096 spp renders per view would double the GPU time on a card shared by a dozen agents, so the reference is the mean of two 2,048 spp halves and the noise is measured between the halves (conservative by about sqrt 2). Orbit: the 8 km box is a few pixels from orbit, so there is no orbit view; from orbit a pixel covers 0.4 to 10 km and clouds there are tested by the slab tables (the atmosphere case has top-of-atmosphere radiance) and, later, by `clouds.lod_reflectance_delta`.

**Ground irradiance** (`clouds.ground_irradiance_err`): orthographic camera 50 m above the ground looking down over the 8 x 8 km box (320 x 320, 25 m pixels), E = pi L / 0.3. Sun elevation 30 and 60 deg (azimuth 240), 2 x 512 spp.

Ground irradiance at 2 x 128 spp: sun elevation 60, mean E (Y) 100.9 W m^-2 under the cloud vs 174.0 clear sky; sun elevation 30, 96.8 vs 98.2, because a cloud at 2 to 6 km casts its shadow 3.5 to 10 km down-sun, mostly outside the 8 km box (the metric still applies, but at sun 30 it mostly tests diffuse light). The box means of the two seed sets agree to 0.04 and 0.26%; single 25 m pixels are noisy (83 to 106% rms at 128 spp), so compare box means or heavily binned maps.

**Findings from tiers 1 and 2 (2026-12-11):**
- **Noise:** at 2 x 256 spp the per-pixel luminance difference between the independent halves is 37 to 48% rms over cloud pixels (FLIP 0.025 to 0.084): deep multiple-scattering paths make heavy-tailed noise. **Corrected after tier 3 (2026-12-11): the noise does not fall as 1/sqrt(spp).** Going from 2 x 256 to 2 x 2,048 spp (8x) cut the per-pixel RMSE only from 48 to 43% (descent), 37 to 36% (side-sun) and 38 to 35% (backlit); FLIP fell from 0.059 to 0.038, 0.041 to 0.031, 0.025 to 0.018. The median per-pixel difference is 17, 7.5 and 9% (descent, backlit, valley-up), but about 1% of cloud pixels hold a firefly in one half and not the other (|difference| above 1.2 of the mean at the 99th percentile), and they dominate the RMSE; 4 x 4 binning only gets to 16 to 19%. So the earlier extrapolation (8% at 4,096 spp) was wrong, and the `clouds.flip_vs_pathtraced` luminance comparison should use a robust statistic (median relative difference, or the RMSE after clamping each half to its 99th percentile) or FLIP, not plain RMSE, until the fireflies are understood. Hypothesis to test first: sun next-event estimation through the Mie forward peak (phase values in the thousands) makes rare huge contributions; a forward-peak-truncated phase for NEE, or more samples per pass with outlier rejection, would show it.
- **The cloud is box-shaped from the side.** S9's density fills 86% of the box's columns, so the 400 m wall taper cannot round the cloud off, and the top is flat at 5.4 km (the flat-lid finding above). The engine's bench scene uses the same box and taper, so the comparison is like for like, but this is not a natural cumulus; re-export when clouds-0005 lands.
- **The `inside` view was invalid in its first 2 x 256 spp and was re-rendered:** Mitsuba only applies a medium to camera rays if the sensor declares it, so the camera inside the box saw straight out of it (sky, ground, shadow). Fixed: a camera inside the box now starts in the cloud medium. It costs about 12 times a view from outside (about 245 s per 32 spp pass on the contended L40S, 4,076 s for 2 x 256 spp) because every path starts deep in the cloud, and it is the noisiest view (FLIP 0.21 between halves, 42% per pixel), so at 512 spp it is a reference for the mean in-cloud luminance (uniform grey, mean Y 17.5, median 13.8), not for per-pixel structure.
- **Blocky circumsolar sky:** the libRadtran sky dome is sampled every 5 deg in zenith and 10 deg in azimuth, so the bright region around the sun is a bilinear rectangle in `backlit`. It affects the sky pixels near the sun, not the cloud pixels, which are lit mostly by the direct sun.


## Deviations from the task text, and why

- **`wc_properties mie` was replaced by `wc_file moments`** with the same libRadtran Mie output. `wc_properties <file> interpolate` crashes uvspec 2.0.6 (invalid `free` in `free_ssprop_struct`, called from `redistribute_caoth`) for tables made by the `mie` tool, and the pre-computed libRadtran Mie tables were never downloaded (`optprop_dl` is empty). The physics is identical: the same MIEV0 Mie moments, all of them, go into DISORT. Consequence: DISORT needs `disort_intcor moments`, which libRadtran refuses for OPAC aerosol, hence the two atmosphere variants.
- **Extra cases** (tau 10, 32, 100, 128; sun zenith 30; view zenith 10, 30, 45, 75; five azimuths) beyond the criteria, for clouds-0008 (lead request after S9).
- **Phase table angles:** 0.1 deg everywhere rather than only near the forward peak.
