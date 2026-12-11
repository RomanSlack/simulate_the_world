# Layer: Bench (`bench`)

> Location note: per [ARCHITECTURE.md section 10](../docs/ARCHITECTURE.md), the bench is a tool, not a runtime layer, so it lives in `bench/` rather than `layers/bench/`. This README is its layer spec (template: [layers/_TEMPLATE.md](../layers/_TEMPLATE.md)). Bench code, paths, references and budgets are protected (CODEOWNERS, [ADR 0005](../docs/decisions/0005-bench-and-gate.md)).

**Maturity:** M1 (Specced)
**Bands:** all (it measures every band; it renders nothing of its own)
**Depends on:** `render-core` (headless device, per-pass GPU timestamps, frame timings), `flight-camera` (path format `stw.path/1` and its evaluator), `procgen-core` (determinism hash of node payloads), every layer's published physics tests
**Depended on by:** every layer (scorecards are how layers reach M3), the merge queue (gate), the owner (gallery contact sheets)

## Purpose

The referee. A headless runner that plays golden camera paths and per-layer scenes through the real engine, measures performance under controlled conditions, runs physics and determinism tests, and appends one scorecard line per run. It is **not** responsible for rendering (`render-core`), camera motion (`flight-camera`), or any layer's realism model. It owns the measurement rules below, the paths, the references, `budgets.toml`, and the gate. Design background: [research 04](../docs/research/04-hill-climbing-and-evaluation.md) sections 4, 6 to 10.

## What reality looks like

For the bench, "reality" is how GPUs and shared machines actually behave while being measured. Every rule below comes from a number someone measured.

| Fact | Number | Source |
|---|---|---|
| An idle GPU drops to a low power state and inflates timings | P5/P8 state; draw measured 2.8 to 7.7 ms that really costs 0.8 to 1.5 ms (3 to 5x) | [S1](../spikes/s1-live-geometry/README.md), journal 2026-12-10 |
| Warm GPU clocks on the reference machine, unlocked | P0, 2,640 to 2,865 MHz (p50 2,730); maximum 3,105 MHz | [S2](../spikes/s2-stack/README.md) |
| Clocks oscillate after work starts | about the first 3 s | NVIDIA CUTLASS measurement guidance (research 04 section 4) |
| Within-run spread of a warm kernel | p5 to p50 within 2%; occasional samples 1.2 to 1.5x slower, attributed to the desktop sharing the GPU (4 monitors) | S2 |
| CPU timings on a loaded machine | load average about 46 on 16 threads made S1's CPU selection numbers (5 to 14+ ms, spikes to 60 ms) unusable as absolutes | S1 |
| wgpu CPU cost per dispatch | 0.5 to 2.9 us; p95 is 2.5x p50 | S2 |
| Synchronous readback every frame | stalls CPU and GPU, lowers clocks, and makes CPU time meaningless | [S0](../spikes/s0-first-light/README.md) limits section |
| Bit-exact CPU/GPU agreement | not automatic: GPU FMA contraction gave up to 0.37 mm difference on a terrain kernel; 26% of samples bit-exact | S2 |
| p99 needs enough frames | at 1,000 frames the p99 rests on 10 samples; at 300 frames on 3 | arithmetic (nearest-rank) |

## Measurement rules (binding for every perf number the bench reports)

1. **GPU lock.** Any run that reports GPU or CPU timings holds `/tmp/stw-gpu.lock` (the same `flock` as [tools/gpu-lock](../tools/gpu-lock)). The bench binary takes the lock itself in timing modes, so nobody can forget. Without the lock it still runs, but writes `perf: null` and `invalid_reasons: ["no_gpu_lock"]`. Lock wait time is recorded and excluded from the mode's wall-time target.
2. **Other GPU users.** Before and after measuring, query `nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv`. Any compute process other than the bench invalidates the run (`other_gpu_compute`). Graphics clients (Xorg, compositor, browsers) are recorded in `desktop.gpu_clients`, and `desktop.in_use` is set if X input was seen in the last 60 s (via `xprintidle` when available). These do not invalidate a run; they explain outliers (AGENTS.md: note whether the desktop was in use).
3. **Warm clocks, then measure.** Each path starts with an unscored warm-up segment (3 s in the golden paths, see `flight-camera`). Measurement starts only when the sampler has seen P0 and graphics clock >= 2,500 MHz for 1 continuous second. If that has not happened after 10 s, the run is invalid (`clock_never_warm`).
4. **Keep the GPU busy.** Frames run back to back, uncapped, headless (no vsync, no sleeps). GPU results are read back 2 frames late through a ring of query buffers, never with a wait in the loop. For isolated per-pass scenes, the measured pass repeats R times per frame (R = 3; S1 used 6) and only warm repeats count. If GPU busy time divided by wall time falls below 90% over the measured window, the run is flagged `gpu_starved` and its GPU numbers are invalid. This is the guard against S1's 3 to 5x inflation.
5. **Record the power state.** A sampler thread polls NVML (or `nvidia-smi --query-gpu=pstate,clocks.gr,clocks.mem,temperature.gpu,power.draw,utilization.gpu`) every 100 ms during the run, as S2 did. All samples go to `out/<run_id>/gpu_samples.jsonl`. The scorecard keeps the summary and `clock_ok` (every sample in the measured window at P0 and >= 2,500 MHz). `clock_ok = false` makes the run invalid for the gate.
6. **Record load average.** `/proc/loadavg` (1 min) at start and end, plus the CPU frequency governor. CPU timings are valid only if both readings are <= 8.0 (one per physical core on the i7-11700). Otherwise CPU numbers are kept but flagged `cpu_loaded` and excluded from the gate. GPU numbers are unaffected unless rule 4 trips.
7. **Clocks are not locked yet.** `nvidia-smi --lock-gpu-clocks` needs root (S2, research 04). Until the owner enables it on the reference runner, every scorecard says `clock_mode: "unlocked"`. When locked, use 2,600 MHz (below the observed unlocked floor of 2,640 MHz, so every run gets the same clock).
8. **Frame time has two halves.** `gpu_ms` = first pass begin to last pass end timestamp of a frame. `cpu_ms` = main-thread wall time for one frame (update, selection readback, record, submit). The perf gate requires **both** p99 <= 10.0 ms. ADR 0005 and AGENTS.md say "p99 frame time" without saying which; S1 showed the CPU half can be the one that fails.
9. **Statistics.** Per-frame values; percentiles by nearest rank; report p50, p95, p99, max per path and per scored segment (and per band for Dive paths). Comparisons of A vs B use interleaved runs (A B A B, >= 5 each in `full`) and Mann-Whitney U on per-run medians (research 04 section 4). Verdicts: `better`, `worse`, `same`, `unknown` (rerun on unknown).
10. **Resolution.** Output 1920x1080 (ADR 0005, HARDWARE.md). Research 04's 2560x1440 example is superseded. Internal render scale is recorded (`render_scale`); see Open questions.
11. **Write as you go.** Each scorecard line is appended to `out/scorecards.jsonl` and flushed (`fsync`) the moment its run finishes. Per-frame data streams to `out/<run_id>/frames.jsonl` during the run. A crash keeps everything measured so far.
12. **Speed-of-light sanity.** A pass whose time drops below 20% of its 7-day median is flagged `suspiciously_fast` (it probably stopped doing work; research 04 anti-gaming rule 9).

## Modes

| Mode | Wall time (excluding build and lock wait) | Runs | Use |
|---|---|---|---|
| `bench quick --layer X` | **<= 60 s** | layer physics tests; determinism hash on 3 frames; perf on `stress-1000mph-100m` at full 1080p, warm-up plus the 10 s stress segment, 2 repeats; layer scenes at 50% resolution for images only | agent inner loop (AGENTS.md "about a minute") |
| `bench full --layer X` | <= 20 min | all golden paths, ABAB x5 against main, all public physics and image tests at full resolution | before a PR |
| `bench gate` | <= 60 min | full on all layers plus held-out paths and references | merge queue, reference runner only |
| `bench nightly` | hours | everything, noise-floor refresh, change-point detection on main | maintainers |

Quick-mode p99 rests on about 1,000 frames per repeat and is labelled `indicative`; only `full` and `gate` p99 values gate merges. Quick-mode images at 50% resolution never produce perf numbers (half resolution lies about cost).

## Representation per scale band

The bench has no geometry. Its "representation" of each band is the scene or path segment that exercises it.

| Band | Exercised by | Scored segment | Handoff to next band |
|---|---|---|---|
| B0 | `dive-orbit-to-valley` from 10^7 m | `band.B0` (d >= 200 km) | segment boundary at d = 200 km, read from `CameraState.band` |
| B1 | same | `band.B1` | boundary at 10 km |
| B2 | same; later `valley-flyover` | `band.B2` | boundary at 1 km |
| B3 | `stress-1000mph-100m` approach; later `valley-flyover` | `band.B3`, `approach` | boundary at 100 m |
| B4 | `stress-1000mph-100m` stress segment (d = 100 m sits on the B3/B4 edge); later `twin-peaks-walk` | `stress`, `band.B4` | boundary at 1 m |
| B5 | `macro-blade` (Phase 2) | `band.B5` | boundary at 1 mm |
| B6 | `macro-blade` end, `dive-orbit-to-grass` end (Phase 2) | `band.B6` | terminal |

Path definitions are in [layers/flight-camera/README.md](../layers/flight-camera/README.md#the-bench-stress-path-stress-1000mph-100m). Files: `bench/paths/stress-1000mph-100m.path.toml`, `bench/paths/dive-orbit-to-valley.path.toml` (Phase 1); `dive-orbit-to-grass`, `dive-grass-to-orbit`, `valley-flyover`, `twin-peaks-walk`, `macro-blade` follow (ARCHITECTURE.md section 9).

## Inputs

- Engine built as a headless binary with `render-core`'s offscreen device and per-pass timestamps (`FrameTimings`, see render-core contract).
- `flight-camera`: `evaluate_path(file, N)` and `pose_hash`.
- `procgen-core`: determinism hash over generated node payloads (integer or quantized fields only, because of S2's FMA finding).
- Each layer's physics tests, exposed as `cargo test -p stw-<id> --test physics` producing JSON results `{ metric, value, unit, threshold, pass }`.
- Public references in `bench/refs/public/` (small tables only; large photo sets in `$STW_DATA/bench/refs/`). Held-out references never in the repo.

## Outputs (contract)

### Scorecard, first fields (`stw.scorecard/1`)

One JSON object per run, one line in `out/scorecards.jsonl`. Fields marked (M3) are null until layers have realism metrics.

```json
{
  "schema": "stw.scorecard/1",
  "run_id": "2026-12-10T14:03:22Z-a1b2c3",
  "valid_for_gate": true,
  "invalid_reasons": [],
  "git": {"commit": "a1b2c3d", "base": "9f8e7d6", "dirty": false},
  "task": {"id": "atmosphere-0004", "layer": "atmosphere", "target_metric": "atmosphere.sky_radiance_rmse"},
  "bench": {"version": "0.1.0", "mode": "quick", "paths_version": "paths-2026.12a"},
  "machine": {"gpu": "NVIDIA GeForce RTX 4070 SUPER", "driver": "580.178.04", "vulkan": "1.4.312",
              "wgpu": "31.0.1", "cpu": "i7-11700", "kernel": "6.14.0-37-generic"},
  "conditions": {
    "gpu_lock": "held", "lock_wait_s": 0.0,
    "clock_mode": "unlocked", "clock_ok": true,
    "pstates_seen": ["P0"], "gr_clock_mhz": {"min": 2640, "p50": 2730, "max": 2865},
    "temp_c_max": 61, "power_w_max": 205,
    "gpu_busy_frac": 0.98,
    "loadavg_1m": {"start": 2.1, "end": 2.4}, "cpu_valid": true, "governor": "powersave",
    "other_gpu_compute": [], "desktop": {"in_use": false, "gpu_clients": ["Xorg"]},
    "warmup_s": 3.0, "repeats": 2
  },
  "perf": {
    "resolution": [1920, 1080], "render_scale": 1.0,
    "paths": {
      "stress-1000mph-100m": {
        "frames": 1000, "terrain_source": "procedural-s1",
        "gpu_ms": {"p50": 1.10, "p95": 1.20, "p99": 1.25, "max": 1.6},
        "cpu_ms": {"p50": 0.9, "p95": 1.1, "p99": 1.3, "max": 2.0},
        "segments": {"stress": {"gpu_ms_p99": 1.25, "cpu_ms_p99": 1.3, "new_nodes_p99": 259}}
      }
    },
    "passes_ms": {"terrain.generate": {"p50": 0.035, "p99": 0.041}, "render.visbuffer": {"p50": 1.04, "p99": 1.19}},
    "dispatches_per_frame_p99": 14,
    "vram_peak_mb": 900,
    "p99_indicative": true
  },
  "physics": {
    "flight.stress_v_over_d_err": {"value": 0.004, "unit": "rel", "threshold": 0.02, "pass": true}
  },
  "determinism": {"node_hash": "e3b0c4...", "pose_hash": "9a1f...", "expected": "e3b0c4...", "pass": true},
  "realism": null,
  "artifacts": {"dir": "out/2026-12-10T14:03:22Z-a1b2c3/"}
}
```

Rules: names are `<layer>.<metric>`; pass names match `budgets.toml` keys; units are explicit; every perf block carries its `conditions`. The example values are illustrative (S1 magnitudes), not results. Agents may add physics metrics through their layer's test output; they may not change the schema (schema changes bump `stw.scorecard/N` and need bench-owner review).

### Other outputs

- `bench/budgets.toml`: per-pass GPU ms lines, initialised from ARCHITECTURE.md section 6 and each layer README's Budgets section.
- `bench/noise.json`: per-metric noise threshold per bench version (research 04 section 6).
- Exit codes: 0 pass, 1 gate failure, 2 invalid run (conditions). Terminal output at most about 20 lines; details in `out/<run_id>/`.
- A contact sheet per run (`out/<run_id>/contact.jpg`), copied to the gallery when the owner should see it.

## Budgets

- GPU time in the shipped frame: **0 ms**. The bench adds only timestamp queries, owned by `render-core`; its instrumentation overhead must stay <= 1% of GPU frame time (metric below).
- VRAM: <= 64 MB for readback rings and image capture.
- Disk: `out/` grows by about 1 MB per quick run (frames.jsonl plus a contact sheet); `bench nightly` prunes runs older than 30 days except scorecards. Public references in git under 50 MB total; photo sets in `$STW_DATA/bench/refs/` (budget 20 GB of the 150 GB on `/data`).
- Wall time: quick <= 60 s, full <= 20 min, gate <= 60 min (modes table).

## Metrics

The bench is measured like any other layer: by whether its numbers can be trusted.

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `bench.perf_noise_p50_pct`: spread of per-run GPU p50 across 5 runs of unchanged main | `stress-1000mph-100m`, `full` | <= 2% (S2 within-run floor) | not measured |
| `bench.perf_noise_p99_pct` | same | <= 5% | not measured |
| `bench.determinism_pass` (data-accuracy test): render the same path twice, compare node hash, pose hash, and image hash | `dive-orbit-to-valley` frames 0, 1000, 3000 | identical, 100% | not measured |
| `bench.idle_detect_rate`: a test pass that sleeps the CPU 5 ms per frame (starving the GPU) is flagged `gpu_starved` or `clock_ok = false` | `bench/scenes/bench/starve` | 10 of 10 runs flagged | not measured |
| `bench.regression_detect_rate`: a test build adding a 0.3 ms busy pass is reported `worse`; unchanged main is reported `worse` in at most 1 of 20 | `stress-1000mph-100m`, `full` ABAB | detect 10/10, false positive <= 5% | not measured |
| `bench.timer_overhead_pct`: GPU frame time with vs without per-pass timestamps | `stress-1000mph-100m` | <= 1% | not measured |
| `bench.quick_wall_s` | `bench quick --layer flight-camera` | <= 60 s | not measured |

## Reference material for evaluation

- Research 04 (bench design, scorecard, gating, anti-gaming) and ADR 0005.
- Spikes S0, S1, S2 measurement sections (the source of rules 1 to 8).
- NVIDIA CUTLASS performance measurement guidelines (warm-up, clocks): https://docs.nvidia.com/cutlass/latest/media/docs/cpp/gemm_performance_measurement_methodology_guidelines.html
- Vulkan timestamp query sample (read back late, no device-wait in the loop): https://docs.vulkan.org/samples/latest/samples/api/timestamp_queries/README.html
- Daly et al., ICPE 2020, change-point detection in CI (E-Divisive): https://arxiv.org/abs/2003.00584
- Realism judges, measured on Wasatch photos vs DEM renders, and the proposed realism-stage composition: [research 06](../docs/research/06-realism-judges.md); scoring tool `bench/judges/judge.py score` ([README](judges/README.md)).

## Open questions

1. **Quick mode: 60 s or 3 minutes?** AGENTS.md says "about a minute"; ARCHITECTURE.md section 9 and research 04 say under 3 minutes. This spec takes 60 s (the later, owner-requested rule). ARCHITECTURE.md section 9 should be corrected.
2. **"p99 frame time" is undefined.** ADR 0005 and AGENTS.md rule 5 do not say GPU, CPU, or present-to-present. This spec gates on GPU p99 and CPU p99 separately (rule 8). Needs an owner nod and a line in ADR 0005.
3. **Output resolution vs render resolution.** The gate says 1920x1080; research 02's budget assumed 1440p output upscaled from about 60%. If upscaling is allowed, does the gate apply at 1080p output with any internal scale? Proposed: yes, output 1080p, `render_scale` recorded, minimum 0.67.
4. **Determinism "on every machine" (AGENTS.md rule 3) conflicts with S2.** Float shader math with FMA is not bit-exact across CPU and GPU, and research 04 already pins golden images per (GPU, driver). Proposed: the cross-machine determinism hash covers integer and quantized node payloads and camera poses only; image hashes are per (GPU model, driver). This needs an ADR 0002 amendment.
5. **Clock locking.** Needs root on the reference runner. Until then rule 7's `unlocked` mode adds up to 8% clock variation (2,640 to 2,865 MHz).
6. **The desktop shares the GPU.** The reference machine drives four monitors; S2 saw outliers to 1.5x. A dedicated runner (ADR 0005 consequences) removes that; until then p99 includes desktop noise, which makes the gate stricter than reality, not looser.
7. **Single reference GPU and many agents.** With the lock, quick runs serialize. At about 40 s of GPU per quick run, the GPU serves at most about 90 quick runs an hour. A second runner or sharding is needed before swarms scale (research 04 open question 7).

## Log

- 2026-12-10: spec written (claude-agent-specs-b). Measurement rules from S0/S1/S2, first scorecard fields, quick mode at 60 s. M0 to M1.
- 2026-12-10: realism judges researched and prototyped (claude-agent-judge, bench-0010): `bench/judges/` scores render sets vs photo sets (KID-DINOv2, CMMD, KID-SigLIP, image statistics, kNN, optional NR-IQA) and aligned pairs (FLIP, LPIPS, DISTS, SSIM); research 06 proposes the G3/G4 composition. Maturity unchanged.
