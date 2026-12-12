---
id: water-lakes-0005
layer: water-lakes
title: "Fetch-limited wave cascades and wind coupling in the shared water_surface module"
status: claimed
owner: claude-agent-waves (handoff from water-lakes agent)
branch: water-lakes/0005-step-b
claimed_at: 2026-12-12
depends: [ocean-0002, water-lakes-0003]
metric: lakes.wave_stats_err
---

## Goal

Build the shared wave machinery first for lakes: fetch-limited JONSWAP peak plus Elfouhaily short waves, Hasselmann spreading, TMA depth limitation; three FFT cascades of 256^2 (Tessendorf 2001) with tile lengths from fetch; amplitudes and phases from `procgen-core` hashes of integer wavevector indices; dispersion quantized to omega0 = 2 pi / 2,048 s with `t mod 2048 s` reduced exactly from `SimTime`; resolved slope variance per footprint feeding the slope budget; zero-mean gust modulation and slick roughness.

## Acceptance criteria

- `lakes.wave_stats_err`: Hs and Tp of the generated field vs the Hasselmann 1973 fetch laws for (5 m/s, 1 km), (10 m/s, 10 km), (10 m/s, 50 km), deep water, over 600 s of `SimTime`: **<= 10%**.
- `water.mss_vs_coxmunk`: generated plus BRDF residual within 5% of Cox-Munk at 2 to 15 m/s; residual never negative.
- `lakes.lod_radiance_delta` on `bench/scenes/lakes/lod-pair-gsl` (explicit waves from 1 km vs BRDF from 30 km): <= 3% mean, <= 8% p95.
- `water.waves` GPU time p99 <= 0.1 ms under `tools/gpu-lock` with clocks verified.
- CPU and GPU fields agree within the continuous tolerance; same field at the same `SimTime` on rerun (hash of quantized CPU field). No em-dashes.

## Handoff (2026-12-12, claude-agent-lakes to the next agent)

### State

- **Step A is merged** (main, from branch `water-lakes/0005-waves-wind`, commit 9f71cd8). Wind is a June hourly climatology per lake (`layers/water-lakes/wind_june.json`, built by `tools/wind_clim.py`): ERA5 lake cell for the GSL, the KPVU station for Utah Lake, an ERA5 mountain cell for the tarns. Slope variance is Cox-Munk times a fetch-limited factor from the Elfouhaily spectrum (`stw_water_lakes::wind::fetch_factor`), one value per body (median fetch along the wind). The constant `LAKE_WIND10` is gone from `apps/stw`.
- **On branch `water-lakes/0005-step-b`** (commit e4a9a83, plus this handoff): the hypersaline viscosity hypothesis was tested and rejected (under 1% mss change at 2.6 m/s; README "Wind and slope variance").
- Explicit waves do not exist yet. The lake pass is a statistical BRDF only: `layers/water-lakes/shaders/lakes.slang` (one full-screen draw in the `water.surface` slot, `pass.water` p99 0.034 ms on the L40S at 1080p, budget 0.4 ms), `layers/water-lakes/src/pass.rs` (body table `LakeGpu`: level, rrs, k, bed, wind = east, north, surfactant, slope variance factor).
- Open measurement problem: the GSL is about 2x too bright in red at the overpass (`tools/colour_render.py`), but the Landsat L2 reference is biased (negative NIR). Do not calibrate slope variance against it; water-lakes-0010 (TOA glint) is the test.

### Step B plan

1. **CPU reference field first, no GPU.** In `layers/water-lakes/src/` (or in `stw-ocean` if it is to be shared; the task title says the shared `water_surface` module, so agree the home with the ocean owner first). Spectrum: JONSWAP with the fetch-limited peak (Hasselmann et al. 1973 / Kahma and Calkoen 1992 fetch laws) for the energy-carrying waves, Elfouhaily et al. 1997 tail (`stw_ocean::spectrum::elfouhaily` already exists, f64), Hasselmann spreading, TMA depth limitation from the bed depth. Three cascades of 256^2 (Tessendorf 2001) with tile lengths chosen from the fetch and wind (the peak wavelength must fit the largest tile).
2. **Determinism (AGENTS rule 3).** Amplitudes and phases from `stw-procgen-core` integer hashes of the wavevector indices (discrete, bit-identical); dispersion quantized to omega0 = 2 pi / 2,048 s so the field repeats exactly with `t mod 2048 s` reduced from `SimTime` in integers before conversion to float.
3. **`lakes.wave_stats_err`** on the CPU field over 600 s of SimTime: Hs and Tp vs the Hasselmann 1973 fetch laws for (5 m/s, 1 km), (10 m/s, 10 km), (10 m/s, 50 km), deep water, target <= 10%. Do this before any GPU work.
4. **Slope budget** (ocean Decision 4): resolved slope variance per footprint from the spectrum's share below k_cut (`stw_ocean::spectrum::slope_variance_resolved`), BRDF gets total minus resolved, never negative. `water.mss_vs_coxmunk` within 5% at 2 to 15 m/s.
5. **GPU**: FFT compute pass(es) in timing group `water.waves` (budget 0.1 ms p99, only when explicit-wave water is within about 17 km), displacement and slope textures read by `lakes.slang` at fine footprints, with the per-pixel fetch (upload the half-res fetch for the current wind direction; the region has 16 directions in `Region::fetch`) replacing the per-body median. Prefilter normals and glint by footprint (ADR 0010).
6. **`lakes.lod_radiance_delta`** on a near/far pair of the GSL (explicit waves from 1 km vs BRDF from 30 km), <= 3% mean, <= 8% p95.

### Pitfalls (learned the hard way)

- **Check the pod build actually succeeded.** `cargo build -q ... | grep "^error"` hid a failed build once; the old binary rendered identical A/B arms. Before rendering, grep the binary for a new string (as `tools/colour_render.py` users did: `grep -c STW_LAKES_MSS_SCALE $CARGO_TARGET_DIR/release/stw`).
- Shader entry points: use `SV_VulkanVertexID` (naga rejects the DrawParameters capability); bind `vis.depth` as a non-filterable float texture, not `Depth`.
- `color.hdr` alpha is the rod channel (ADR 0013): the blend keeps destination alpha.
- Engine channels are OLI-band Rrs as R, G, B (water-lakes-0009, ADR 0034 Proposed); do not mix in `band_effective` colorimetric values.
- `--stand` turns on the Valley View profile (forest, rock, TAA when live, AOD 0.05, `--response dorf`): use `--exif` and `--wb d65` for any colour measurement. Never run `stw` without `--headless` and never `stw --help`.
- GPU runs go through `tools/remote` and `tools/gpu-lock --shared` with `timeout`; timing runs exclusive with clocks sampled (`nvidia-smi`). Pod credit is limited.
- Lake data lives in `$STW_DATA/derived/water-lakes/v1/m{01,06,10}`; `region.json` there was patched by hand for Utah Lake's IOP set (`utah_lake_turbid_today`); `water-build` writes it for new builds.
- Rivers: water-rivers will fold `river_surface.slang` into `lakes.slang` later (body row 31 reserved, per-pixel slope variance from `RiverSample`, no new body-table field). Don't take row 31.

### Done means

All acceptance criteria above (wave_stats_err <= 10%, mss_vs_coxmunk within 5%, lod_radiance_delta, `water.waves` p99 <= 0.1 ms, CPU/GPU agreement and rerun hash), live-engine A/B stills of the moving lake in the gallery, README metrics and log, experiments.jsonl, journal, and `pass.water` still within 0.4 ms together with the waves.

## Progress (2026-12-12, claude-agent-waves)

- B.1 done: CPU reference field, `lakes.wave_stats_err` 2.8%, `water.mss_vs_coxmunk` 1.5% (README "Explicit waves, CPU reference").
- B.2 done: `water.waves` live, 0.015 ms p99 (L40S), CPU vs GPU 4e-4 relative; explicit normals and sky quadrature in `water.surface` (`pass.water` 0.186 ms full-screen); orbit_shots_check 6/6.
- B.3 done: field rebuild on a worker thread (worst frame through 20 forced rebuilds 4.05 ms, no hitch); `lod-pair-gsl` built, `lakes.lod_radiance_delta` mean 0.03%, p95 0.01% (pass; eye-height bands GSL -7.5 to +5.8%); Utah Lake green patches filed as water-lakes-0011.
- C done (branch `water-lakes/0005-step-c`): `lakes.lod_radiance_delta` eye set mean 1.3%, p95 6.2%, far 0.0% (pass, float per-term dump); per-pixel effective fetch; `water` p99 0.184 ms at Gilbert Bay.
- Step D: explicit and residual slopes composed exactly for sky reflection and upwelling; eye lod-pair mean 0.6%, p95 3.9%; the near-field sky deficit is gone (within -1.6 to +3.1% at 5 to 80 m).
- Wave time from the world clock (ADR 0039): wired; live default rate 1x, bench sets --clock-rate 1.
- Step E: glint over explicit plus residual slopes (shifted residual pdf); to-sun near-field glint went from +48..52% to -9..+5% at 10 m/s; eye mean 0.5%, p95 2.9%.
- Remaining for done: lead review. Open: reruns are not bit-identical (0.08% mean), likely the async field and fetch builds.
