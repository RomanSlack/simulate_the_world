---
id: clouds-0003
layer: clouds
title: "Mitsuba 3 path-traced cumulus reference scenes"
status: claimed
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

## Progress (claude-agent-cloudref, 2026-12-11)

- Done: exporter (`layers/clouds/tools/cumulus-export`, S9 CPU density frozen with provenance; determinism hash identical across thread counts), libRadtran sun and sky, scene (volpath max depth 20,000, tabphase from clouds-0002, albedo 0.99999, ground 0.3), depth test, cloud-pixel masks, `finish` dry-run on synthetic data.
- Running on the rented L40S pod: `layers/clouds/tools/reference/render_remote.sh` (detached; stop with `pkill -f render_remote.sh`), chunks of at most 5 minutes via `tools/remote`, each its own `tools/gpu-lock --shared` call on the pod, yielding to a waiting timing run after the first pass of a chunk; accumulators pulled back after each chunk; `finish` runs here after each tier and logs `TIER n FINISHED` / `ALL RENDERS FINISHED` to `/data/stw/refs/clouds/cumulus/remote.log`. Tier 1 (the minimal clouds-0008 set) is done and committed; side-sun and ground sun 30 of tier 2 too; `inside` is being re-rendered after a fix (its camera was not in the medium). Tier 3 (608 passes to 2 x 2,048 spp) needs roughly 15 to 25 hours on the contended pod.
- Left after a tier finishes: commit the manifest and `cumulus_box_lum_vs_tau.csv`, fill the Mitsuba tables in `bench/refs/public/clouds/README.md` from `cumulus_box_manifest.json`, gallery captions for `310-cloudref-mitsuba-*.jpg`, the layer README log line, then `status: review`.
