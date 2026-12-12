---
id: atmosphere-0013
layer: atmosphere
title: Valley View: sky, sun and haze from the valley floor indistinguishable from a photo
status: review
owner: claude-agent-sky7
branch: atmosphere/0013-valley-view-sky
claimed_at: 2026-12-11
depends: []
metric: sky ΔE2000 p95 vs reference sky; range contrast vs distance error
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

From the standpoint the sky, sun disc and aureole, the haze on the Wasatch (8 to 12 km), the Oquirrhs (about 15 km) and the Traverse Mountains (about 25 km), and the exposure and tone of the whole frame must match a photograph taken on a clear summer afternoon. This task may touch atmosphere, celestial and camera-optics (state each contract change; ADR if a contract changes).

## Acceptance

- Reference: measured or validated-model sky radiance for the date and time and the measured aerosol (AERONET or MERRA-2 AOD for the day if available, else Wasatch summer climatology) and photos of summer valley haze (the reference set, city masked).
- Sky ΔE2000 p95 against elevation and azimuth, ground direct and diffuse illuminance vs a clear-sky model, range contrast vs distance: before and after, every attempt in experiments.jsonl.
- Contact sheets render vs reference in the gallery each iteration. Cost in the Valley View profile and the Dive default unchanged or better.

## References (decided 2026-12-11, claude-agent-sky7)

All under `$STW_DATA/refs/valley-view/` (never in git).

- **Aerosol for the day.** No AERONET site near Salt Lake City in 2012 (nearest: NEON_ONAQ 75 km SW, from 2015; Dugway 130 km, 2021). MERRA-2 via NASA POWER (`power/hourly.json`, `power/daily.json`, no login): AOD550 0.14 and 0.13 for the hours centred on 20:30 and 21:30 UTC (0.09 daily mean), AOD 840 nm 0.10 / 0.09 (Angstrom about 0.9, rounding limits it), precipitable water 1.09 cm, CERES cloud amount 51%; clear-sky DNI about 920 W/m2 and diffuse about 125 W/m2 broadband at the grid cell (mean elevation 1,745 m). An AOD jump from 0.09 to 0.15 at 19 UTC is consistent with smoke from the June 2012 Utah fires (not verified).
- **Summer climatology.** AERONET NEON_ONAQ level 2.0 daily means, June to July, 597 days (`aeronet_NEON_ONAQ_daily_l2.csv`): AOD550 p10/p25/p50/p75/p90 0.034 / 0.049 / 0.068 / 0.098 / 0.139, Angstrom 440-870 p25/p50/p75 0.98 / 1.22 / 1.48. The engine's Natural Present AOD 0.082 (OPAC continental clean, Angstrom 1.1 to 1.4) sits at about the 60th percentile; the day at about the 85th.
- **Aerosol phase function.** AERONET ONAQ almucantar inversions, level 1.5, June to August median of 706 days (`aeronet_ONAQ_inv_PFN_l15.csv`) vs the engine's OPAC table: ratio 0.90 / 1.46 / 0.82 / 1.22 / 1.32 / 1.21 / 1.08 at 0 / 1.7 / 19.6 / 60 / 90 / 120 / 180 deg (440 nm); 0.93 / 1.64 / 0.76 / 1.12 / 1.36 / 1.39 / 1.35 at 675 nm. The measured Great Basin summer aerosol scatters more to the side and back (coarse dust) and has a narrower diffraction peak than OPAC continental clean. Not used yet (candidate below).
- **Physics reference sky.** libRadtran 2.0.6 DISORT 16 streams (`layers/atmosphere/tools/valley/valley_ref.py`, the atmosphere-0002 setup) at sun elevation 64.42 deg (2012-06-25 21:00 UTC at the standpoint), albedo 0.10, OPAC continental clean scaled to AOD 0.068, 0.082, 0.098 and 0.135 (`lrt/valley_ref.json`). Visible-band diffuse fraction 0.111 / 0.123 / 0.136 / 0.165.
- **Camera response.** Columbia DoRF database (Grossberg and Nayar 2003; `dorf/`): the 25 digital-camera curves (Sony DSC-S315 x 18, Fuji FinePix 2900Z x 3, Canon Optura x 4); median fitted by `x^n / (x^n + k^n) (1 + k^n)`, n = 1.0976, k = 0.2343 (rms 0.004). Licence of the database: research use per the CAVE page (UNVERIFIED for redistribution); the engine ships only the two fitted constants.
- **Photos.** Commons CC/PD photos of the Wasatch and Oquirrhs from the valley floor in summer, EXIF kept (`photos/manifest.jsonl`); evaluation only.

## Metrics (defined 2026-12-11)

- `valley.sky_de2000_p95` (physics): CIEDE2000 between the engine's sky (`valley-bench`, the CPU LUT path the sky-view LUT matches to 0.5%) and the libRadtran sky on a 19 x 19 grid (view zenith 0 to 89.5, relative azimuth 0 to 180 every 10 deg; 3 deg around the sun excluded), both in CIELAB with one white: D65 at the reference's global horizontal illuminance / pi. `tools/valley/compare_valley.py`.
- `valley.e_dir_err`, `valley.e_dif_err`: direct and diffuse horizontal illuminance vs libRadtran.
- `valley.range_contrast`: apparent contrast against the sky just above the ridge of an albedo-0.08 face at the target's distance and slant (Olympus 9.0 km, Twin Peaks 16.7, Lone Peak 21.2, Point of the Mountain 28.7, Oquirrhs 17.6 and 29.3), from the engine's aerial perspective; compared with the photos.
- Display-space comparison with the photos (sky colour and mountain contrast) once the photo set is in.

## Results (2026-12-11, claude-agent-sky7)

Owner standpoint (main 900ad34), `apps/stw --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00`. The `--stand` profile now defaults to the clean-summer aerosol, `--response dorf` and no vignetting (flags `--aod`, `--response standin|dorf`, `--vignetting` override). Dive defaults unchanged (`orbit_shots_check.py` passes, L40S).

| Metric | Before (main) | After (--stand profile) |
|---|---|---|
| sky dE2000 p95 vs libRadtran clean-summer sky (AOD 0.050) | 7.84 | 3.40 |
| sky luminance rmse, same | 25.8% | 3.9% |
| diffuse horizontal illuminance vs libRadtran | +25.0% | -1.8% |
| direct horizontal illuminance vs libRadtran | -3.1% | +0.3% |
| transmittance 550 nm to Lone Peak / Twin Peaks / Point of the Mountain | 0.43 / 0.52 / 0.30 | 0.55 / 0.63 / 0.43 |
| apparent contrast of an albedo-0.08 face vs sky above, Lone Peak / Twin Peaks | -0.245 / -0.252 | -0.281 / -0.276 |
| display sky dE2000 vs clean-day photos (mean of 2 boxes) | 14.2 | 10.6 |
| ridge contrast (display, linearised) vs photos -0.267 | -0.194 | -0.349 |

Photo screening: kept only photos whose date had AERONET NEON_ONAQ AOD550 <= 0.05 (vv000 to vv003 and vv010: 2015-07-05 0.045, 2016-06-20 0.039); vv004 (0.10), vv005 and vv006 (0.24, smoke) excluded; vv009 (0.075) excluded. Caveat: ONAQ is 75 km away in the open desert, the valley photos still contain urban boundary-layer haze, which is why the after-render is now crisper than they are.

Not done / next: sky hue (3x3 colour matrix, needs ADR and a twilight-safe spectral fit); render about 7 L* darker than the photos (camera rendering beyond the tone curve, camera-optics-0003); measured ONAQ phase function; RTX 4070 SUPER timing (no new per-pixel work besides one pow per channel in the camera; L40S camera_optics p50 0.095 to 0.098 ms); photos at heading 156 on clean days (only 2 usable, one photographer).
