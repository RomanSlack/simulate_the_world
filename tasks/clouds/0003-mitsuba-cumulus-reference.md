---
id: clouds-0003
layer: clouds
title: "Mitsuba 3 path-traced cumulus reference scenes"
status: done
owner: claude-agent-cloudref
branch: clouds/0002-0003-cloud-refs
claimed_at: 2026-12-10
depends: [clouds-0002, clouds-0005]
metric: clouds.flip_vs_pathtraced (provides the reference)
---

## Goal

Build the `bench/scenes/clouds/cumulus-box` reference. Export a procedural cumulus field from the CPU `cloud_density` to a Mitsuba 3 grid volume, then render brute-force path-traced references for the four bench views.

## Context

ARCHITECTURE.md section 6b names Mitsuba 3 as the truth reference; see also the spec's Metrics section. The engine and the reference must use the same density function. Export from `stw-clouds`'s CPU reference; never re-implement it in Python.

## Acceptance criteria

- **Exporter:** an 8 x 8 x 4 km box at 25 m voxels (320 x 320 x 160) written to Mitsuba's `.vol` format, extinction in 1/m, from a fixed snapshot and seed. Record the determinism hash of the exported grid.
- **Mitsuba scene:**
  - integrator `volpath` with max depth at least 1,000 (clouds need hundreds of bounces);
  - `tabphase` with the Mie table from clouds-0002;
  - single-scattering albedo 0.99999;
  - a directional sun and an environment sky, with radiances from the `atmosphere` layer's CPU functions (or from Bruneton's reference until those exist; record which);
  - Lambertian ground, albedo 0.3.
- **Renders:**
  - four views (sun behind camera, side sun, backlit silver lining, from below) at 960 x 540 and 4,096 spp;
  - a ground-irradiance map for `clouds.ground_irradiance_err`;
  - a noise estimate per view (FLIP between two renders with independent seeds), so the metric threshold sits above reference noise.
- **Storage:** EXRs under `$STW_DATA/bench-refs/clouds/` (not in git), with a manifest and checksums in `bench/refs/public/clouds/`. Record render times.
- No em-dashes.

## Outcome (claude-agent-cloudref, 2026-12-11, for review with tiers 1 and 2)

- **Delivered:** exporter (`layers/clouds/tools/cumulus-export`, S9 CPU density frozen with provenance; determinism hash identical across thread counts), libRadtran sun and sky (recorded as `libradtran`, not Bruneton), scene (volpath max depth 20,000 with no roulette, tabphase from clouds-0002, albedo 0.99999, ground 0.3), depth test, cloud-pixel masks, and renders of all five views (descent-sunbehind, side-sun, backlit, valley-up, inside) plus ground irradiance at sun 30 and 60, each as two independent seed sets so the noise is measured. EXRs under `$STW_DATA/bench-refs/clouds/exr/`; manifest with checksums, render times and noise in `bench/refs/public/clouds/cumulus_box_manifest.json`.
- **Deviation from the criteria: 2 x 256 spp (views) and 2 x 128 spp (ground), not 4,096 spp.** Tier 3 (to 2 x 2,048 and 2 x 512) is **parked** by the lead (pod budget, 2026-12-11) and **needs a lead go with a pod-hour estimate**: 608 passes, about 6 pod-hours on an idle L40S and about 10 on a contended one (448 passes of the four outside views at 16 to 21 s, 112 inside-view passes at about 100 s idle and 250 s contended, 48 ground passes at about 18 s). To run it: `STW_MAX_TIER=3` in the environment of `layers/clouds/tools/reference/render_remote.sh` and of the `cumulus_ref.py render` call it makes on the pod (it resumes the saved accumulators).
- **What the noise means for use:** at 2 x 256 spp the per-pixel luminance difference between the halves is 37 to 48% over cloud pixels for the four outside views (FLIP 0.025 to 0.084) and 42% for `inside` (FLIP 0.21, so only its region mean is usable); the outside-view 512 spp means are fine for FLIP thresholds of 0.1 and for region or binned luminance comparisons, not for per-pixel RMSE. Even 4,096 spp would leave about 8% per pixel, so `clouds.flip_vs_pathtraced`'s luminance RMSE should be computed on binned pixels in any case. Ground irradiance box means agree between the halves to 0.3%.
- **Tier 3 (approved by the owner 2026-12-11), paused part-way for a session reset:** 422 of 608 passes done. descent-sunbehind, side-sun and backlit are at 2 x 2,048 spp; valley-up at 2,048 + 1,216. **Left: 186 passes**, about 3.5 to 8.5 L40S hours: valley-up set b 26 passes (about 43 s each), inside 2 x 56 (100 to 250 s each), ground irradiance el30 and el60 4 x 12 (about 18 s each). The accumulators in `$STW_DATA/refs/clouds/cumulus/acc/` and on the pod (`/workspace/stw/refs/clouds/cumulus/acc/`) are identical (checked by md5 at the stop). **Resume** from the repo root: `STW_MAX_TIER=3 setsid nohup nice -n 19 bash layers/clouds/tools/reference/render_remote.sh > /dev/null 2>&1 < /dev/null &` (5-minute chunks; `finish` runs here when tier 3 completes, and `cumulus_ref.py finish` can be run any time for a partial manifest). Do not edit `render_remote.sh` while it runs (bash reads it by byte offset). If the pod was reset, seed it first with `STW_PUSH_DATA="refs/clouds bench-refs/clouds/cumulus-box.vol"` and recreate `/workspace/venv-cloudref` (python3 -m venv; pip install mitsuba==3.9.1 numpy).
- **Finding from tier 3:** 8x more samples cut per-pixel RMSE only from 37-48% to 35-43%; about 1% firefly pixels dominate it (median difference 7.5 to 17%). Compare with FLIP or a robust statistic, not plain RMSE (details in `bench/refs/public/clouds/README.md`).
- **Renders:** L40S pod via `tools/remote`, chunks of at most 5 minutes per `gpu-lock --shared` hold; the first 26 passes ran on the reference machine. Log `/data/stw/refs/clouds/cumulus/remote.log`.
