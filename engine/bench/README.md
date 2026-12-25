# Layer: Bench (`bench`)

> Location note: per [ARCHITECTURE.md section 10](../docs/ARCHITECTURE.md), the bench is a tool, not a runtime layer, so it lives in `bench/` rather than `layers/bench/`. This README is its layer spec (template: [layers/_TEMPLATE.md](../layers/_TEMPLATE.md)). Bench code, paths, references and budgets are protected (CODEOWNERS, [ADR 0005](../docs/decisions/0005-bench-and-gate.md)).

**Maturity:** M1 (Specced; runner, conditions, golden paths and quick mode implemented on a stand-in scene, bench-0002 to 0004; noise floor, A/B compare and determinism hashes, bench-0005 to 0007; `quick`/`full` on the live Dive engine and CI, bench-0012)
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
2. **Other GPU users.** Before and after measuring, read the process table of `nvidia-smi`. Any compute process (type `C` or `C+G`; every wgpu program shows as `C+G`) other than the bench invalidates the run (`other_gpu_compute`). Graphics clients (Xorg, compositor, browsers) are recorded in `desktop.gpu_clients`, and `desktop.in_use` should be set if X input was seen in the last 60 s (`xprintidle` is not installed, so `null` in scorecards for now; `bench compare` reads GNOME's idle time over D-Bus instead, `org.gnome.Mutter.IdleMonitor.GetIdletime`, and records `desktop.idle_s`). These do not invalidate a run; they explain outliers (AGENTS.md: note whether the desktop was in use).
3. **Warm clocks, then measure.** Each path starts with an unscored warm-up segment (3 s in the golden paths, see `flight-camera`). Measurement starts only when the sampler has seen P0 and graphics clock >= 2,500 MHz for 1 continuous second. If that has not happened after 10 s, the run is invalid (`clock_never_warm`).
4. **Keep the GPU busy.** Frames run back to back, uncapped, headless (no vsync, no sleeps), with 6 frames in flight. GPU results are read back late through render-core's ring of query buffers, never with a wait in the loop. A light frame (under about 2 ms of GPU) from a loaded CPU still starves the GPU, so the runner adds an independent **ballast pass** (`bench.ballast`, render-core's test `BusyPass`, default 1.5 ms per frame, `--ballast-ms`) at the end of every frame. The ballast keeps the clocks up and the queue full; it is **excluded from `gpu_ms`** (`gpu_ms` = frame bracket minus ballast) and included in the busy fraction. This replaces the first draft's "repeat the measured pass R = 3 times": repeats multiply the CPU record cost too, and S1b showed repeats alone do not keep clocks up when the CPU half dominates. `gpu_busy_frac` per measured block = mean GPU frame time including ballast x frames / wall time between the block's first and last submit. Below 90% in any block the run is flagged `gpu_starved` and invalid. This is the guard against S1's 3 to 5x inflation; `clock_ok` (rule 5) is the direct check.
5. **Record the power state.** A sampler thread polls NVML (or `nvidia-smi --query-gpu=pstate,clocks.gr,clocks.mem,temperature.gpu,power.draw,utilization.gpu`) every 100 ms during the run, as S2 did. All samples go to `out/<run_id>/gpu_samples.jsonl`. The scorecard keeps the summary and `clock_ok` (every sample in the measured window at P0 and >= 2,500 MHz). `clock_ok = false` makes the run invalid for the gate.
6. **Record load average.** `/proc/loadavg` (1 min) at start and end, plus the CPU frequency governor. CPU timings are valid only if both readings are <= 8.0 (one per physical core on the i7-11700). Otherwise CPU numbers are kept but flagged `cpu_loaded` and excluded from the gate. GPU numbers are unaffected unless rule 4 trips.
7. **Clocks are not locked yet.** `nvidia-smi --lock-gpu-clocks` needs root (S2, research 04). Until the owner enables it on the reference runner, every scorecard says `clock_mode: "unlocked"`. When locked, use 2,600 MHz (below the observed unlocked floor of 2,640 MHz, so every run gets the same clock).
8. **Frame time has two halves.** `gpu_ms` = first pass begin to last pass end timestamp of a frame. `cpu_ms` = main-thread wall time for one frame (update, selection readback, record, submit). The perf gate requires **both** p99 <= 10.0 ms. ADR 0005 and AGENTS.md say "p99 frame time" without saying which; S1 showed the CPU half can be the one that fails.
9. **Statistics.** Per-frame values; percentiles by nearest rank; report p50, p95, p99, max per path and per scored segment (and per band for Dive paths). Comparisons of A vs B use `bench compare` (bench-0006): interleaved blocks in two processes, paired effect with a bootstrap CI, exact Wilcoxon signed-rank on the pairs (Mann-Whitney U on block medians reported alongside; research 04 section 4 proposed MWU on per-run medians, see "A/B compare" for why the paired test decides). Verdicts: `better`, `worse`, `same`, `unknown` (rerun on unknown). Never compare two separate `quick` or `full` scorecards by eye: see the noise floor below.
10. **Resolution.** Output 1920x1080 (ADR 0005, HARDWARE.md). Research 04's 2560x1440 example is superseded. Internal render scale is recorded (`render_scale`); see Open questions.
11. **Write as you go.** Each scorecard line is appended to `out/scorecards.jsonl` and flushed (`fsync`) the moment its run finishes. Per-frame data streams to `out/<run_id>/frames.jsonl` during the run. A crash keeps everything measured so far.
12. **Speed-of-light sanity.** A pass whose time drops below 20% of its 7-day median is flagged `suspiciously_fast` (it probably stopped doing work; research 04 anti-gaming rule 9).

## Measurement pitfalls (image metrics)

- **Clipping in 8-bit stills.** A radiance mean measured from tone-mapped 8-bit stills is biased wherever pixels clip, and the bias is not symmetric between arms: sparse bright pixels (sun glint on explicit waves, specular sparkle) lose far more energy to clipping than a smooth highlight of the same mean. In water-lakes-0005 one exposure clipped 25 to 32% of the glint pixels and turned a +24% delta into -24%. Before scoring any image metric, report the fraction of pixels at or near 255 per arm; if it is not near zero, merge a second exposure several stops shorter (`layers/water-lakes/tools/lod_pair.py` `hdr()`, 5 EV) or read linear float from the GPU.
- **Invert the response the run actually used.** Compare linear signal, not display values, and check which camera response the run had: `--stand` switches to the DoRF response (and AWB unless `--wb d65`), so inverting the StandIn curve on those stills is wrong. In water-lakes-0005 that, plus clipping, turned a measured -4 to +3% band delta into +11 to +18%. Pass `--response` explicitly, or better:
- **Read linear float from the GPU when the metric is radiance.** A pass can dump its own terms (`STW_LAKES_TERMS` in water-lakes: per-pixel float radiance averaged over every frame of the run), which removes tone mapping, clipping, quantization and the response from the measurement and averages hundreds of frames for free.
- **Stills must match the live pipeline.** A headless still the owner never sees is not evidence. Until 2026-12-12, headless `--stand` stills rendered without TAA while the live app had it on: single-sample blades aliased into dotted strips with near-black specks (0 near-black pixels with TAA on, 179 off, on the summer near grass; gallery 1477). Every headless `--stand` image score before that date, bench/mountains included, came from a different pipeline than the owner's view, so re-baseline before comparing. Since then `--stand` turns TAA on for headless runs too; `--taa off` remains for A/B. Give TAA enough `--warm` frames to converge (400 at Valley View, where the horizon pages also need them). The same rule applies to every live-only default: check `apps/stw/src/main.rs` for `args.live()` before trusting a still.

## Modes

| Mode | Wall time (excluding build and lock wait) | Runs | Use |
|---|---|---|---|
| `bench quick --layer X` | **<= 60 s** | layer physics tests; determinism hash on 3 frames; perf on `stress-1000mph-100m` at full 1080p, warm-up plus the 10 s stress segment, 2 repeats; layer scenes at 50% resolution for images only | agent inner loop (AGENTS.md "about a minute") |
| `bench full --layer X` | <= 20 min | all golden paths, ABAB x5 against main, all public physics and image tests at full resolution | before a PR |
| `bench gate` | <= 60 min | full on all layers plus held-out paths and references | merge queue, reference runner only |
| `bench nightly` | hours | everything, noise-floor refresh, change-point detection on main | maintainers |

Quick-mode p99 rests on about 1,000 frames per repeat and is labelled `indicative`; only `full` and `gate` p99 values gate merges. Quick-mode images at 50% resolution never produce perf numbers (half resolution lies about cost).

## Running the bench (implemented: bench-0002 to 0007)

```sh
cargo build --release -p stw-bench
target/release/bench quick --layer flight-camera   # or render-core; about 25 to 30 s plus lock wait
target/release/bench full --layer render-core      # both golden paths, every segment, per band
target/release/bench compare main self             # A/B: did my change make it better or worse? (about 60 s)
target/release/bench det [--software]              # determinism hashes only, JSON per path
target/release/bench idle-detect --runs 10         # bench.idle_detect_rate (1 control + 10 starved runs)
target/release/bench poses                         # pose hashes of every path vs paths.toml (CPU only)
python3 bench/tools/noise.py runs|compares out/...jsonl RUN_ID...   # noise-floor summaries (bench-0005)
python3 bench/tools/run_summary.py out/<run_id>    # loop period vs GPU time per block
python3 bench/tools/charts.py timeline out/<run_id> chart.png   # frame times over the clock trace
```

- **Lock.** The binary takes `/tmp/stw-gpu.lock` exclusively itself (waiting if needed; the wait is printed and recorded as `lock_wait_s`, excluded from `wall_s`). Under `tools/gpu-lock <cmd>` it detects the ancestor's exclusive lock (`held_by_parent`) instead of deadlocking on it; under `tools/gpu-lock --shared` it cannot upgrade, so it reports `no_gpu_lock`. `--no-lock` forces the unlocked path: determinism, physics and images still run, `perf` is `null`, `invalid_reasons` contains `no_gpu_lock`, exit code 2.
- **What `quick` does** (in order): determinism on 3 frames of each golden path (see "Determinism" below), the layer's physics metrics, 50% resolution images into `out/<run_id>/contact.ppm` (never timed), then perf: warm segment until the clocks are warm, then the stress segment (frames 1,300 to 2,299) twice back to back.
- **Layer hooks.** `layers/<id>/tests/physics.rs`, if present, is run with `cargo test --release -p stw-<id> --test physics` and every stdout line that parses as `{metric, value, unit, threshold, pass}` lands in `physics`. No layer has one yet. Until then the bench computes the metrics it can from public APIs: flight-camera's `flight.stress_v_over_d_err`, `flight.stress_agl_err_m`, `flight.v_over_d_max_interactive`; render-core's `render.vis_mismatch_frac` (fixed-clusters, 50% resolution in quick, full in full).
- **Outputs.** `out/scorecards.jsonl` (one line per run, `fsync`ed), and `out/<run_id>/`: `scorecard.json`, `frames.jsonl` (one line per measured frame: CPU and GPU ms, per-pass ms, segment, band, distance, v/d, submit time; flushed every 50 frames), `gpu_samples.jsonl` (every power-state sample, flushed per line), `contact.ppm`.
- **CPU half (rule 8)** is the frame's own work: path evaluation, stand-in parameters, uniform writes, and render-core's record plus submit (`cpu_ms_record`). The frame-pacing wait and the bench's own bookkeeping are excluded. `frame_ms` = max(CPU, GPU) per frame (ADR 0005).

### A/B compare (bench-0006)

`bench compare A B` answers "is B faster or slower than A, and by how much". Use it instead of comparing two `quick` scorecards: two separate runs differ by up to 1.7% (quick p50) to 13% (full p50 on a contended machine) with nothing changed, while `compare` reports a confidence interval and a minimum detectable effect, and says `unknown` when it cannot tell.

```sh
bench compare main self                            # main vs this checkout's binary
bench compare e345d5c target/release/bench         # any git rev vs a binary
bench compare self "self --inject-ms 0.3"          # self-test: a fake 0.3 ms regression
bench compare main self --pairs 20 --frames 200 --threshold-pct 2.0   # the defaults
```

- **Arms.** Each arm is `self` (the running binary), a path to a bench binary, or a git revision (exported with `git archive` and built once into `$STW_DATA/bench/revs/<sha12>/`, cached). Extra arguments for that arm go in the same quoted string. Both arms must have `bench serve`, so revisions before this change cannot be compared.
- **Design.** Takes the exclusive lock once, starts both arms as child processes (`bench serve`), warms them alternately until the clocks have been warm for 1 s, then runs `--pairs` (default 20) pairs of `--frames` (default 200) stress frames each, order alternating AB, BA, AB, ... so drift and order effects cancel. Every block is preceded by `--lead` (30) unmeasured frames. The arms never run at the same time, and the GPU never idles between blocks.
- **Fresh scenes (default).** An arm rebuilds its whole scene (all GPU buffers, behind a padding buffer whose size changes per block) after every block that hands over to the other arm; the rebuild overlaps the other arm's measuring. Reason: each process has its own fixed offset of up to about 1.5% (measured A/A), so blocks from one long-lived process pair are not independent and the CI came out 4x too narrow (a false `better` in 1 of 5 A/A runs with `--no-fresh`). Rebuilding cut the run-to-run SD of A/A effects from 0.85% to 0.57% (500-frame blocks) but did not remove the offset (open question 13). `--no-fresh` keeps one scene per arm.
- **Valid pairs.** A pair counts only if both blocks have `clock_ok` (all 100 ms samples at P0 and >= 2,500 MHz), busy >= 0.8 and all frames, and no other GPU compute process was seen during it (a background thread polls `nvidia-smi` every 500 ms; polling between pairs instead idled the GPU and dropped the next block's clock). The run is `invalid` (exit 2) without the lock, the sampler, warm clocks, or at least 8 valid pairs.
- **Statistics** (`compare.rs`, `stats.rs`). Per block: GPU p50 and p99, CPU p50 and p99, each pass's p50. Effect = exp(median of ln(B/A) over pairs) - 1, with a 95% percentile bootstrap CI over pairs (4,000 resamples, fixed seed, so the same data always gives the same verdict). Tests: exact Wilcoxon signed-rank on the paired log ratios (decides) and exact Mann-Whitney U on the block medians (reported). Verdict per metric: `worse`/`better` if p < 0.01 **and** the CI excludes 0 **and** the effect exceeds `--threshold-pct` (default 2%; with 1%, 1 false `worse` and 1 false `better` in 25 A/A runs, with 2% none, because the CI does not include the per-process offset); `same` if the whole CI lies within the threshold; otherwise `unknown` (rerun with more pairs). Gated metrics: GPU p50 and p99, and CPU p50 and p99 when load average <= 8 (else report-only); passes are report-only. Overall: `worse` if any gated metric is worse; `better` if the primary (GPU p50) is better and nothing is worse; `same` if the primary is same and every other gated metric is same or better; otherwise `unknown`.
- **Minimum detectable effect** is printed for the run's own noise: MDE = exp(3.42 x SD(ln ratio) / sqrt(0.955 n)) - 1 (two-sided alpha 0.01, power 80%, signed-rank efficiency 0.955). It is not reported below 8 valid pairs.
- **Why signed-rank, not the Mann-Whitney U of rule 9.** Blocks are paired in time; the pairing removes the slow drift (thermal, other agents' load) that MWU treats as noise. On the 25 A/A runs both tests gave the same false `worse` count (1, at a 1% threshold); the paired test has the smaller MDE. MWU p is still in the output.
- **Output.** A terminal table (<= 20 lines), `out/compares.jsonl` (one `stw.compare/1` line per run, fsynced) and `out/<run_id>/compare.json` with every block. Exit code 0 better or same, 1 worse, 2 invalid, 3 unknown.
- **`bench serve`** is the arm side (line protocol on stdin/stdout: `warm N`, `block K F L [rebuild]`, `quit`); it takes no lock (the parent holds it). `--inject-ms X` adds a busy pass that counts in `gpu_ms` (the regression self-test).

### Determinism (bench-0007)

Every `quick` and `full` run renders the 3 determinism frames of **both** golden paths twice and checks three hashes (`det.rs`), split by what AGENTS.md rule 3 says must be identical where:

| Hash | Covers | Identical across | Pinned in |
|---|---|---|---|
| `pose_hash` | camera poses (flight-camera `pose_hash`, pure f64) | every machine | `paths.toml` `pose_hash_det` |
| `node_hash` | the set of nodes the GPU selected and generated, by **stable identity** (`NodeId` = cell shift plus 64-bit lattice corner, never the pool slot), sorted; plus the CPU reference generator's height at each node's centre as raw f64 bits | every machine, CPU or GPU (llvmpipe included) | `paths.toml` `node_hash_det` |
| `image_hash` | depth bits of every pixel of the visibility buffer | one (GPU model, driver) | `image-hashes.toml` |
| `image_id_hash` (recorded, not gated) | depth bits plus the stable identity of the cluster each pixel's slot names plus the triangle index | one (GPU model, driver), once ties are deterministic | not pinned |

- **Why stable identity.** Pool slots are claimed with atomics, so the cluster index in the visibility buffer changes run to run while the picture does not (open question 11 of bench-0002). The stand-in shader now writes `(level, ci, cj, shift)` per slot; the CPU turns it into 64-bit lattice coordinates with the level origins it computed (32-bit lattice coordinates wrap at the coarse Dive levels: the first llvmpipe run found 44,924 duplicate ids on the Dive before this). `image_id_hash` maps each pixel's slot to that identity. It is not gated yet: it differed between the two renders inside 2 quick runs and between processes on the stress path (all while other agents' CUDA jobs shared the GPU), while depth never differed; per-pixel dumps of 6 frames x up to 9 renders taken later were all identical. Likely cause: at exactly equal depth the visibility buffer's `atomicMax` keeps the larger `slot << 7 | triangle`, and which slot a cluster gets depends on scheduling. A tie-break on identity instead of slot is a render-core change (follow-up).
- **Why GPU heights are not in the node hash.** S2 measured up to 0.37 mm CPU/GPU difference from FMA contraction. Quantizing does not make that bit-identical: with ~10^6 vertices per frame some value always lies within 0.37 mm of a rounding boundary. So the cross-machine hash takes the discrete GPU decision (which nodes) plus the CPU reference payload (IEEE f64, no FMA contraction in Rust, no libm: the octave amplitudes are now exact powers of two instead of `exp2`); GPU float output is covered per device by the image hash. This is the split proposed in open question 4 (ADR 0002 amendment still to be written).
- **Pinning.** `node_hash_det` was pinned from the reference GPU and reproduced on llvmpipe (`cargo test -p stw-bench --test det`, about 15 s on llvmpipe). A changed generator, path or selection changes it on purpose: rerun `bench det`, check the change is intended, update `paths.toml`. Image hashes: add a `[[pin]]` per (path, GPU, driver) to `image-hashes.toml` from `bench det` output; unpinned GPUs only check render-twice repeatability.
- `bench det [--software] [--path NAME]` prints the hashes as one JSON line per path without timing anything (wrap reference-GPU runs in `tools/gpu-lock --shared`; for llvmpipe set `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json` so the NVIDIA driver is not touched).
- **Unpinned paths next to the golden ones** (not in `paths.toml`, no hashes): `dive-orbit-to-valley-wgs84` (written by `make_paths.py`, render-core-0010) is the golden dive with `planet = "wgs84"` and its target moved onto the real terrain (2,886.32 m ellipsoidal), the Dive app's default; the golden `dive-orbit-to-valley` still names no planet and ends 569 m above the WGS84 terrain. `make_paths.py` regenerates the two golden files byte-identical. `dive-orbit-to-summit` is the lead's hand-made fly-in path. When the bench moves off the stand-in onto real terrain, the WGS84 copy is the candidate to replace the golden dive (with a new `paths_version`).

### The Dive engine under the bench (bench-0012)

`bench quick` and `bench full` now play `apps/stw`'s engine: the same frame graph the window shows (apps/stw is a library, `stw_app`; `bench/src/dive.rs`), rendering offscreen at 1920x1080, uncapped, 6 frames in flight, with the ballast pass, the 100 ms power sampler, warm-up, busy, load and determinism rules above. The app's defaults are used (albedo, placeholders, sun visibility, target 4 px, 256 page uploads per frame) except the HUD, which is off. `--clouds` and `--micro` pass through to the engine. `--standin` keeps the old stand-in runs; `bench compare`, `serve`, `idle-detect` and `det` still use the stand-in (follow-up).

```sh
CARGO_BUILD_JOBS=4 nice -n 19 cargo build --release -p stw-bench
tools/gpu-lock nice -n 19 target/release/bench quick                  # stress-glo30 stress x2 after warm + approach, ~35 s
tools/gpu-lock nice -n 19 target/release/bench full                   # dive-orbit-to-summit, stress-glo30, valley-walk
tools/gpu-lock nice -n 19 target/release/bench full --clouds          # or --micro
tools/gpu-lock nice -n 19 target/release/bench full --path valley-walk  # Valley View profile only (gate 41.7 ms)
target/release/bench bake-walk                                        # regenerate bench/paths/valley-walk.path.toml
target/release/bench poses                                            # pose hashes, stand-in and engine paths
```

- **Paths** (`bench/paths/engine.toml`): `dive-orbit-to-summit` (the Dive as the owner flies it, 5,000 scored frames, B0 to B5), `stress-1000mph-100m-glo30` (approach, stress, exit; quick scores the stress segment twice after playing warm and approach unscored, so terrain streams in as in flight), `valley-walk` (ADR 0019 Valley View profile: 100 m walk at 1.4 m/s from 40.701214 N 111.858794 W along heading 156, eye 1.7 m, pitch 2, fov_y 40, pans +-60 deg, 2012-06-25 21:00 UTC; written by `bench bake-walk` from terrain's `height_at` level 32). Each path carries its own gate: 10.0 ms (Dive, ADR 0005) or 41.7 ms (Valley View, ADR 0019); the exit code checks each path against its own gate.
- **CPU half** of an engine frame: path evaluation with the terrain distance query, `Engine::render`'s work before submit (`engine_cpu_ms`) and render-core's record plus submit. Not counted: the pacing wait and the bookkeeping after submit. Each frame in `frames.jsonl` carries `cpu_detail` (path_eval, terrain_prepare, terrain_residency, terrain_select, engine_other, counts of generated clusters and page uploads) and `sched_wait_ms` (run-queue wait of the main thread from `/proc/thread-self/schedstat`), so a CPU spike can be told apart from a busy machine.
- **Determinism** per engine path: the pose hash over the determinism frames (CPU, pinned in engine.toml, every machine), and the GPU terrain selection read back after holding each determinism pose for 60 frames, twice (the second pass after visiting the others): the desired-leaf hash must repeat (gated); the drawn-cluster hash is recorded (it depends on residency and did not repeat on valley-walk with `--micro`). No image hash yet: the engine's exposure adapts with history, so a still is only repeatable after it converges (follow-up: hash `vis.depth`).
- **Budget table**: the scorecard's `perf.groups` lists every timing group with p50/p95/p99 over all frames, the worst band's p99, and its budget line from the app's HUD table (`engine::group_budget`). Per band, `perf.paths.<p>.bands.<B>.passes_ms` has the same.
- **Desktop**: `conditions.desktop.in_use` now comes from GNOME's idle monitor (open question 12, engine runs only).

#### The frame gate in one command (`bench gate`, fast-gate, 2026-12-25)

```sh
cargo build --release -p stw-bench
target/release/bench gate --list     # the plan: paths, pictures, gates, number of runs
target/release/bench gate            # the measurement; start it WITHOUT tools/gpu-lock
```

It plays the three paths of `bench/paths/engine.toml`, each with default flags and with its full picture, one after the other, and ends with one table.

| Path | Picture | Judged as | Gate |
|---|---|---|---|
| `dive-orbit-to-summit`, `stress-1000mph-100m-glo30` | default flags | the gate (ADR 0005, ADR 0019 decision 2) | 10.0 ms p99 |
| same | full picture | the target we plan for, not the gate | 10.0 ms p99 |
| `valley-walk` | default flags | comparison with older scorecards only: this is not the Valley View picture | 41.7 ms p99 |
| same | full picture | the gate of the Valley View profile (ADR 0019) | 41.7 ms p99 |

- **Full picture** (`--full-picture`, needs `--path`) is `--clouds --trees --grass --shrubs --rock --forest --materials analytic`, the `FULL` set of `bench/swarm_set.sh`. On `valley-walk` it adds what `stw --stand` turns on: TAA, clean-summer air, measured camera response and white balance, sky visibility from the horizons, near-terrain shadows, the Valley View cloud march, the albedo and cumulus snapshot of the date. Background work is applied when it is ready, as in the live window. `dive::Flags::full_picture` is the one place to change it; it is a copy of `build_engine` in `apps/stw/src/main.rs`, so change both.
- **Single switches** for `quick` and `full`: `--clouds --micro --trees --grass --shrubs --rock --forest --materials analytic|pvt --taa`. All off by default.
- **Lock holds.** Every run takes the exclusive lock itself for at most 280 s, loading included (`--cap-s` lowers that). A full picture is split into parts of at most 1,800 scored frames (`--part K/N`), and the table pools the frames of all parts. Parts after the first rest 500 unscored frames at their first pose, so that pages, plants and clocks are there. That hides the loading that flight brings with it at those joints, so never compare the p99 of a split run with that of an unsplit one.
- **A run at its cap** is killed (`timeout`, then SIGKILL 10 s later) and leaves `<id>.failed.json`. The next run starts only when no process of it is left; if one is still alive after 20 s, the command stops there. A run also stops itself when `bench gate` is gone.
- **Files.** `out/gate/<commit>-<binary>-<card>-env<switches>-full/<id>.json` is the scorecard of a run: flags (`engine`), `STW_*` variables (`env`), profile, graphics card, commit, clocks and power states, graphics memory. `table.md` is the table. A second start skips the runs that are there and repeats failed ones. Another build, graphics card or set of `STW_*` variables gets its own folder, so `bench gate` and `STW_X=0 bench gate` never share results. `--out DIR` changes the parent folder only.
- **Time and needs.** 12 runs: at most 56 minutes plus lock waits (the caps); the real time on the RTX 4070 SUPER is not measured yet. Graphics memory by the allocator at the end of a run (RTX PRO 4500, 2026-12-25): 1.1 GB with default flags, 2.4 GB with the full picture, pipelines and driver on top. Data: `$STW_DATA/derived` as for `stw`, for the Valley View sky also `clouds/snapshots/era5-2012-06-25T21-blcu.stwc`. Close other programs that use the card and keep the load average below 8.
- **Exit code:** 0 the gate rows pass, 1 one is over, 2 a run failed or its conditions do not count (verdict `not valid`; the last column says why: `clock_not_ok`, `gpu_starved`, `cpu_loaded`, `other_gpu_compute`). With `cpu_loaded` (load average above 8) the CPU half is shown but not judged.
- **To prove that it works** without timing: `bench gate --quick --shared` plays one twelfth of every path under the shared lock. Its numbers are not results.

#### First engine scorecards (2026-12-11, RTX 4070 SUPER, desktop in use)

Exclusive `tools/gpu-lock` runs, clocks 2,715 to 2,835 MHz at P0 in every run (`clock_ok`), load average 8 to 40 (the owner was working: `cpu_loaded`, so the CPU numbers are not valid for the gate under rule 6), the owner's Blender holding a compute context in some runs (`other_gpu_compute`). **Every run is invalid for the gate as `gpu_starved`** (busy 0.62 to 0.94): the engine's own CPU spikes (below) leave the GPU idle; the clock check passed throughout, so the GPU numbers are at full clock. Run ids in `bench/experiments.jsonl`.

| Run | Path | GPU p50 / p95 / p99 ms | CPU p50 / p95 / p99 ms | Gate |
|---|---|---|---|---|
| default | dive-orbit-to-summit (5,000) | 1.73 / 2.61 / 2.88 | 1.36 / 20.97 / 22.79 | GPU pass, CPU fail (10) |
| default | stress-glo30 (2,300) | 1.65 / 2.24 / 2.58 | 0.93 / 20.36 / 22.04 | GPU pass, CPU fail |
| `--clouds` | dive | 3.38 / 4.43 / 5.05 | 1.14 / 26.86 / 29.52 | GPU pass, CPU fail |
| `--clouds` | stress-glo30 | 2.68 / 4.40 / 5.16 | 1.55 / 25.12 / 30.46 | GPU pass, CPU fail |
| `--micro` | dive | 2.00 / 10.11 / 10.64 | 0.87 / 47.75 / 52.08 | both fail |
| `--micro` | stress-glo30 | 2.16 / 9.04 / 11.83 | 1.30 / 22.19 / 50.21 | both fail |

Per band (default, dive): GPU p99 B0 2.53, B1 2.76, B2 3.04, B3 2.78, B4 2.94, B5 2.90 ms; CPU p99 20.9 to 29.0 ms in every band. With `--micro` the B4/B5 GPU p50 rises from 2.2 to 9.2 ms. Valley View numbers are in the log entry below.

**Why the CPU half fails:** `TerrainGpu::prepare_gpu`'s residency block costs 16 to 28 ms on about 1 frame in 4 and about 0.002 ms on the others, in every band (even in B5 with about 6 generated clusters per frame); run-queue wait is p50 0, p99 about 1 ms, so it is work, not scheduling. Task [terrain-0014](../tasks/terrain/0014-residency-cpu-spikes.md).

#### Budget table: every slice vs what the engine measures (default flags, `bench full`)

Budgets from each layer README, ARCHITECTURE section 6 and ADR 0017/0018; measured = group p99 over both Dive paths (worst band p99 in brackets), run `2026-12-12T01:09:07Z-...-4183267`. Sums count each line once (sub-lines are inside their parent; see the notes).

| Slice | Owner | Budget ms | Measured p99 ms | Status |
|---|---|---|---|---|
| Terrain: generation 0.3 + select 0.2 + raster 0.7 | terrain | 1.2 | 1.93 (B4 2.06) | in, over |
| Atmosphere + aerial perspective | atmosphere | 0.5 | 0.76 (B1 0.90) | in, over |
| Celestial (from headroom) | celestial | 0.08 | 0.03 | in |
| lighting.sun | lighting-gi | 0.8 | 0.41 | in |
| lighting.horizon (page builds) | lighting-gi (app feed) | 0.1 | 0.85 (B2 1.69) | in, over |
| lighting.sky, env, reflect, held indirect, margin | lighting-gi | 1.1 | 0.01 (stubs) | missing |
| Camera optics (exposure, sensor, finish) | camera-optics | 0.4 | 0.40 (B2 0.65) | in, at the line |
| Material resolve: terrain/soil/rock share (app.surface_resolve stand-in) | materials (ADR 0017) | 0.3 | 0.05 | stand-in |
| Material resolve: rest of the 1.5 line (materials ADR 0018 proposes 0.8 of it) | materials | 1.2 | 0 | missing |
| Water surface (`pass.water`, inside material resolve) | ocean, water-lakes | (0.4) | 0 | missing |
| Vegetation envelope (ADR 0017; 3.0 until the clouds split is accepted) | grass, shrubs, trees, ecology | 3.0 | 0 | missing |
| Clouds | clouds | 1.5 (0.6 below 1 km, proposed) | 3.40 with `--clouds` (B2 3.74) | off by default, over |
| Ground detail below data resolution | terrain-micro | 1.5 (no ADR line) | 8.90 with `--micro` (B4 9.61) | off by default, over |
| TAAU | render-core | 0.3 | 0.01 (placeholder) | missing |
| Glue: bridge, present, SH9 readback, placeholders | app | 0.13 (from headroom) | 0.09 | in |

- **Sum of budget lines** (ARCHITECTURE section 6, counting terrain-micro's unapproved 1.5 separately): 10.0 ms, 11.5 with terrain-micro.
- **Sum of measured p99s of what is in the frame today** (default flags): 4.5 ms; the real frame p99 is 2.9 ms because the groups do not peak on the same frame.
- **The gap, written down:** what is in today costs 2.9 ms p99, and at their worst bands four pieces are over their own lines (terrain +0.9, horizon +1.6, atmosphere +0.4, camera optics +0.25 ms). Still missing: vegetation 3.0, materials 1.2 (+ water 0.4 inside it), lighting 1.1, TAAU 0.3, clouds 1.5 (measured 3.4), ground detail 1.5 (measured 8.9). At their budget lines the missing pieces add 7.1 ms (8.6 with ground detail) to the 2.9 ms measured: 10.0 to 11.5 ms, before the over-budget pieces are fixed. With clouds at today's measured 3.4 ms it is 11.9 ms; with ground detail at its measured 8.9 ms as well, 20.8 ms. The CPU half is the first failure: 22 ms p99 (terrain-0014).

### Stand-in scene (until the terrain layer and the real Dive exist)

The golden paths fly over a **stand-in** (`terrain_source: "stand-in/s1-clipmap"`, `src/standin.rs`, `shaders/standin_terrain.slang`): spike S1's integer-lattice heightfield (same hash, octaves and ridged octaves) on a camera-centred clipmap of 8 x 8-cell clusters, generated and frustum-culled entirely on the GPU every frame into render-core's cluster pools, then drawn by render-core's visibility passes (`render.vis_clear`, `render.vis_raster_hw`, `render.vis_resolve`). It lies in the plane tangent to the sphere at the path origin with the curvature as a paraboloid. Relief is masked near each path's track (flat valley floor within 50 m of the stress track, S1's mountains beyond 1.5 to 6 km; Twin Peaks flattened within 5 m of the summit) so the paths stay above ground and the stress AGL is exactly 100 m, as it will be once flight-camera-0004 bakes the path against real terrain. Its numbers are a load stand-in, not engine numbers: it regenerates every visible cluster every frame (`bench.standin_terrain` costs more than S1b's incremental generation), and its cells project to about 2 to 8 px instead of S1b's <= 4 px. Replace it with the real terrain layer as soon as one exists; the scorecard's `terrain_source` changes then, so before/after comparisons across that change are invalid by construction.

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
| `bench.perf_noise_p50_pct`: spread of per-run GPU p50 across 5 runs of unchanged main | `stress-1000mph-100m`, `full` | <= 2% (S2 within-run floor) | **full: 12.9%** over 5 runs (missed: other agents' unlocked CUDA work held the GPU at P2 and 1,500 to 2,500 MHz in 4 of 5 runs; clock vs p50 correlation -0.94). **Quick: 1.7%** over 10 runs (robust SD 0.44%). Main e345d5c, 2026-12-11, load 16 to 63, desktop idle, `other_gpu_compute` in every run. `bench/noise.json`. For judging a change use `bench compare` (`bench.regression_detect_rate`) |
| `bench.perf_noise_p99_pct` | same | <= 5% | **full: 172%** (one run at 2,415 MHz median clock had p99 4.9 ms; same cause). **Quick: 4.4%** over 10 runs (2.5% without the one run whose clock never warmed) |
| `bench.determinism_pass` (data-accuracy test): render the same path twice, compare node hash, pose hash, and image hash | `dive-orbit-to-valley` frames 0, 1000, 3000 | identical, 100% | **100%**: pose, node and depth image hashes identical render to render on both golden paths in every run since bench-0007 (about 25 runs); node and pose hashes identical on the RTX 4070 SUPER and llvmpipe (`cargo test -p stw-bench --test det`); node and image hashes pinned. `image_id_hash` not gated (open question 11). Dive frames 300 / 2,000 / 4,000 |
| `bench.idle_detect_rate`: a test pass that sleeps the CPU 5 ms per frame (starving the GPU) is flagged `gpu_starved` or `clock_ok = false` | `bench/scenes/bench/starve` | 10 of 10 runs flagged | **10 of 10** flagged `gpu_starved` (busy 0.60 to 0.79; `clock_ok` stayed true in every run, so the busy check is what catches them); the unstarved control run is not flagged (busy 0.992). 1,000 stress frames per run, ballast 3.0 ms, load 37 |
| `bench.regression_detect_rate`: a test build adding a 0.3 ms busy pass is reported `worse`; unchanged main is reported `worse` in at most 1 of 20 | `stress-1000mph-100m`, `full` ABAB | detect 10/10, false positive <= 5% | **unchanged: 0 of 20 `worse`** at the default 2% threshold (blocks A and B; at 1%, 1 of 20). **Injected: 7 of 10 `worse` (+18.1 to +20.6%; expected about +19%), 3 refused as invalid (4, 6 and 7 valid pairs: the GPU sat at its 220 W power cap and 23 to 25 of 40 blocks fell below 2,500 MHz), none `same` or `better`; target 10/10 missed because of the validity gate, not a missed detection**. `bench compare`, 20 pairs x 200 frames, about 55 s per run. Within-run MDE median 1.3%; A/A effect SD across runs 0.77% |
| `bench.timer_overhead_pct`: GPU frame time with vs without per-pass timestamps | `stress-1000mph-100m` | <= 1% | not measured |
| `bench.quick_wall_s` | `bench quick --layer flight-camera` | <= 60 s | 11.1 to 12.0 s over 5 runs (excluding build and lock wait; ballast 3.0 ms). `render-core` quick: 13.4 to 15.5 s. `full`: 36 s |

### Proposed consistency metrics (from spike S7; not implemented yet)

[Spike S7](../spikes/s7-consistency/README.md) measured the scale-consistency contract (AGENTS.md rule 4) on S1's terrain and found that the README's old gate, popping as on-screen displacement `pop_px_p99 <= 0.5 px`, **catches nothing**: S1 passed it at 0.055 px while its shading pops were plainly visible (S7 gallery 131). At a 4 px target, popping is a shading problem. Proposed scorecard metrics, owned by the layer that generates the content (`terrain` first), run by the bench. Implementation is a follow-up task (it needs the layer's real shading on the GPU, not a CPU copy, and the renderer's previous-frame selection):

| Metric | How | Proposed gate | S7 measurement |
|---|---|---|---|
| `terrain.consistency_height_bias` | Per level, 10^4 random nodes (all if fewer): parent vs the union of its four children over the parent footprint, evaluated **as rendered** (mesh and interpolation, not the continuous function), 64 x 64 points per node. Value: abs(mean over nodes of children minus parent mean height) / parent cell size. Report per level, never only end to end (errors partly cancel). About 30 s, CPU or compute | **<= 1% of the parent cell at every level** | S1 fails at levels 0 to 4 (1.36 to 1.91%, +314 m at the root); zero-mean octaves pass (max 0.52%); standard error under 0.002% at 10^4 nodes |
| `terrain.consistency_luma_bias` | Same nodes, shaded with the layer's real shading at the bench sun: mean change in shaded luma per split, 8-bit sRGB | **abs(bias) <= 0.5 levels at every level**; tracked, not yet gated: cumulative drift <= 2 levels over the levels the Dive traverses | S1 fails at the root (+3.7 levels); both variants within 0.22 elsewhere; drift -3.0 levels over 20 levels (unresolved roughness) |
| `terrain.pop_luma` | Dive path: render every frame a second time with the previous frame's node selection and the same camera; pop = abs(delta Y') per pixel. Also report pop over camera-motion change | **fraction of pixels with pop > 2 levels <= 1e-4, at p99 over frames** | S1 fails (6.7e-3); zero-mean plus geomorphing passes (2.4e-6) |
| `terrain.pop_px_p99` | On-screen displacement of the surface between selections | sanity check only, 0.5 px | S1 0.055 px (passes, while visibly popping) |

S7's caveats carry over: means hide spread and texture changes; T-junction crack pixels, residency lag, streaming misses, material and shadow LOD are not covered; fog attenuates far pops by about a third, so measure with the shipped fog and once without.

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
4. **Determinism "on every machine" (AGENTS.md rule 3) conflicts with S2.** Float shader math with FMA is not bit-exact across CPU and GPU, and research 04 already pins golden images per (GPU, driver). Implemented in bench-0007 as: the cross-machine hashes are the pose hash and the node hash (GPU-selected node set by stable identity plus the CPU reference payload, verified equal on the RTX 4070 SUPER and llvmpipe); image hashes are per (GPU model, driver). Quantizing GPU heights was rejected (some value always sits within 0.37 mm of a rounding boundary). Still needs the ADR 0002 amendment to make it binding.
5. **Clock locking.** Needs root on the reference runner. Until then rule 7's `unlocked` mode adds up to 8% clock variation (2,640 to 2,865 MHz).
6. **The desktop shares the GPU.** The reference machine drives four monitors; S2 saw outliers to 1.5x. A dedicated runner (ADR 0005 consequences) removes that; until then p99 includes desktop noise, which makes the gate stricter than reality, not looser.
7. **Single reference GPU and many agents.** With the lock, quick runs serialize. At about 40 s of GPU per quick run, the GPU serves at most about 90 quick runs an hour. A second runner or sharding is needed before swarms scale (research 04 open question 7).

8. **Busy fraction is estimated, not measured.** `gpu_busy_frac` = sum of per-frame GPU durations / wall time between submits, because render-core's `FrameTimings` exposes durations only. Absolute begin and end timestamps per frame (one more field from the existing query ring) would give true GPU idle gaps. Proposed as a render-core contract addition.
9. **Rule 2 is strict on a shared machine, and the lock is unfair.** Every wgpu program shows as `C+G`, so another agent's unlocked GPU run invalidates a bench run (`other_gpu_compute`). That is correct (it does steal GPU time). But Linux `flock` grants shared locks while exclusive waiters queue, so a steady stream of `tools/gpu-lock --shared` users starves exclusive (timing) runs (seen today: waits of 8 to 25 min). A fair lock (a ticket queue) would bound the wait. Update 2026-12-11: the gate in `tools/gpu-lock` helps only when every user runs the new script. 9 of 17 worktrees still had the gate-less copy, their shared runs kept the lock busy, and an exclusive bench block waited 1 h 47 min (01:05 to 02:53); several agents also ran GPU tests and CUDA scripts with no lock at all (every baseline run saw `other_gpu_compute`, some at P2 2,475 MHz). Fix: make `tools/gpu-lock` resolve to one shared copy (for example `/data/stw/bin/gpu-lock`) so worktrees cannot run stale versions.
10. **The stand-in costs more than it measures.** `bench.standin_terrain` regenerates every visible cluster each frame (0.5 to 1.0 ms of the 1.5 to 2.0 ms GPU p50), which dilutes render-core changes. It goes away with the real terrain layer; until then compare `passes_ms` per pass, not only `gpu_ms`.
11. **Image determinism hashes depth only.** bench-0007 maps slots to stable node identities (`image_id_hash`), but at exactly equal depth the visibility buffer's `atomicMax` keeps the larger `slot << 7 | triangle`, so the id hash can still differ between renders (seen in 2 quick runs on a contended GPU). Fix in render-core: break ties on a stable key instead of the slot. Until then `image_hash` covers depth only and `image_id_hash` is recorded, not gated.
12. **`desktop.in_use` is null in scorecards.** `xprintidle` is not installed, but GNOME's idle monitor works over D-Bus without installing anything (`gdbus call --session --dest org.gnome.Mutter.IdleMonitor --object-path /org/gnome/Mutter/IdleMonitor/Core --method org.gnome.Mutter.IdleMonitor.GetIdletime`, milliseconds). `bench compare` uses it; `quick` and `full` should too (small follow-up).
13. **Process offsets limit one compare to about 2%.** Every bench process carries its own fixed GPU-time offset (A/A effects vary with SD 0.8% across runs, while one run's CI is about half as wide as that spread). Rebuilding the scene inside the process (fresh scenes) helped only partly, so the cause is probably not only buffer placement (candidates: shader pipeline compilation, driver state per process). Next: respawn both arms every few pairs and bootstrap over process pairs, which makes the CI honest and should allow a 1% threshold.
14. **Clocks move inside `clock_ok`.** Blocks with all samples at P0 and >= 2,500 MHz still range from 2,520 to 2,865 MHz, and the GPU sits on its power cap (`clocks_event_reasons` 0x4, 216 of 220 W) with the 3 ms ballast. Normalising by clock (cycles) did not remove the A/A spread offline; locking clocks (rule 7, needs root) would.

## Log

- 2026-12-11: bench-0012 (claude-agent-gate1). `bench quick|full` run `apps/stw`'s engine (apps/stw is now also a library, `stw_app`; `Engine::read_selection` added) on `dive-orbit-to-summit`, `stress-1000mph-100m-glo30` and the Valley View `valley-walk` (ADR 0019, gate 41.7 ms, `bench bake-walk`), with per-path gates, per-frame CPU breakdown and run-queue wait, a per-group budget table, engine determinism (pose hash pinned, held-pose leaf hash repeat). First exclusive scorecards on the RTX 4070 SUPER (desktop in use, load 8 to 40): **GPU half passes 10 ms with default flags** (dive p99 2.88, stress 2.58 ms) **and with `--clouds`** (5.05 / 5.16), **fails with `--micro`** (10.64 / 11.83); **the CPU half fails on every path** (p99 22 to 30 ms default/clouds, 50 to 52 with micro) because terrain's residency block spends 16 to 28 ms on 1 frame in 4 (terrain-0014). Valley View at the lead's standpoint (40.701214 N 111.858794 W, heading 156): GPU p99 3.45 ms, 5.03 with clouds, against 41.7; CPU p99 51.2 ms (fails) and 33.3 with clouds (load-dependent). Every run is invalid as `gpu_starved` (the CPU spikes idle the GPU; clocks were at P0 2,715 to 2,835 MHz throughout); a 5 ms ballast did not fix it (rejected). CI added: `.github/workflows/ci.yml` (pinned Slang download, build, clippy -D warnings, nextest with GPU-only binaries excluded in `.config/nextest.toml`), green on run 48911896573 (368 tests passed). Maturity unchanged (M1): the gate has run, but no run is valid yet.
- 2026-12-10: spec written (claude-agent-specs-b). Measurement rules from S0/S1/S2, first scorecard fields, quick mode at 60 s. M0 to M1.
- 2026-12-11: bench-0005 to 0007 (claude-agent-bench2). `bench compare` (interleaved A/B in two `bench serve` processes, paired effect, bootstrap CI, signed-rank, MDE, verdicts), `bench det` (pose, node and image hashes; node hash by stable identity plus CPU reference heights, equal on llvmpipe), `--inject-ms`, `bench/noise.json`, `tools/noise.py`, `make_noise_json.py`, `reanalyse_compare.py`. Noise floor of separate runs: quick p50 1.7%, full p50 12.9% on a contended GPU. Compare: 0 of 20 false `worse` at 2%, injected 0.3 ms 7 of 10 `worse` and 3 refused as invalid (clock drops at the power cap). Clocks cannot be locked without root. Open questions 13, 14 added. Maturity unchanged (M1).
- 2026-12-10: bench-0002 to 0004 (claude-agent-bench). `bench quick|full|idle-detect|poses` in Rust on render-core and flight-camera: self-taken GPU lock, 100 ms power-state sampler with `clock_ok`, warm-up until 1 s of P0 above 2,500 MHz, a ballast pass instead of R repeats (rule 4), load average, JSONL scorecards fsynced per run. Golden paths `stress-1000mph-100m` (approach, stress, exit) and `dive-orbit-to-valley` with pinned pose hashes, over a stand-in terrain from S1. S7's consistency metrics added as proposed. First numbers: stress GPU p50/p99 1.59/2.07 ms, quick 11 to 12 s, quick p50 noise 2 to 7%. Experiments in `bench/experiments.jsonl`.
- 2026-12-10: realism judges researched and prototyped (claude-agent-judge, bench-0010): `bench/judges/` scores render sets vs photo sets (KID-DINOv2, CMMD, KID-SigLIP, image statistics, kNN, optional NR-IQA) and aligned pairs (FLIP, LPIPS, DISTS, SSIM); research 06 proposes the G3/G4 composition. Maturity unchanged.

- 2026-12-12: [Olympus inspection path](../docs/goals/olympus-four-views.md), valley-view-0006. Six live captures across four distances plus the reverse traversal. Diagnostic only, outside the golden path manifest.
