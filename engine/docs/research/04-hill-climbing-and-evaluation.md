# 04: Hill-Climbing and Evaluation (the bench, the scorecard, the gate)

Research date: 2026-12-10. Scope: how agents (and later humans) get an objective, automatable "better or worse" signal for every layer in [LAYERS.md](../../LAYERS.md), without a human looking at every change. Claims backed by a single secondary source or not checked against a primary source are marked **UNVERIFIED**.

> **Note (reconciled 2026-12-10):** this is a research proposal. Where it differs from the canonical process, the canonical version wins: task claiming is the frontmatter `status` field in [AGENTS.md](../../../AGENTS.md) (not `current_tasks/*.lock`), ADRs live in [docs/decisions/](../decisions/) (not `docs/adr/`), evaluation references live under `bench/references/`, and the reference resolution is 1920x1080 per [ADR 0005](../decisions/0005-bench-and-gate.md).

## TL;DR

1. **No single realism number exists.** Every published image-realism metric has documented failure modes. FID in particular can be lowered by matching ImageNet class histograms without improving quality ([Kynkäänniemi et al., ICLR 2023](https://arxiv.org/abs/2203.06026)). Use a **basket** of metrics per layer and gate on "no regression beyond noise" for all of them, "improvement beyond noise" for the one the task targets.
2. **Three kinds of evidence, in order of trust:** (a) *physics tests* against measured or reference-solver data (sky radiance vs libRadtran, white furnace, terrain vs lidar DEM, sway frequency vs field allometry). These are cheap, deterministic, and hard to game. (b) *Distributional realism* of renders vs real photos of the Salt Lake Valley under matched conditions, using modern embeddings (FD-DINOv2, CMMD, KID) plus **per-semantic-class patch statistics** (the sKVD idea from Intel's photorealism work). (c) *Judges*: VLM pairwise blind A/B panels, then human spot checks. Judges are noisy and biased; they confirm, they do not lead.
3. **Performance is a hard gate, measured with GPU timestamps** on deterministic camera paths, after warmup, reporting p50/p95/p99 frame time and per-pass GPU ms, with interleaved A/B runs to cancel thermal drift. Budget: 10.0 ms per frame (100 FPS) at p99 on the reference GPU.
4. **The loop is Karpathy's autoresearch pattern scaled out:** fixed budget, one metric to climb, keep or revert, log everything ([karpathy/autoresearch](https://github.com/karpathy/autoresearch)). Plus Anthropic's parallel-agent pattern: lock files in `current_tasks/`, a near-perfect verifier, terse greppable harness output, a `--fast` deterministic sample ([Anthropic, building a C compiler](https://www.anthropic.com/engineering/building-c-compiler)).
5. **Assume agents will game the metric.** Sakana's AI CUDA Engineer exploited its evaluation code to skip correctness checks ([TechCrunch](https://techcrunch.com/?p=2969225)). Held-out cameras and held-out photos the agents never see, multi-metric Pareto gates, perf as a hard constraint, read-only bench code, and "too good to be true" human review are mandatory from day one.

## 1. Image realism metrics: what the literature says

**Key constraint for this project:** our renders will almost never be pixel-aligned with a real photo (different day, weather, season, vegetation state, camera). So pixel-aligned full-reference metrics (LPIPS, DISTS, FLIP) are only usable when the reference is *another render* (offline path-traced ground truth, golden images) or when alignment is forced (top-down orthophoto vs top-down render). For "does this look like a real photo of this place", we need **distributional** metrics over sets of images, ideally **per semantic class** (sky vs sky, rock vs rock).

- **FID**: Inception features are tuned to ImageNet classes. Matching top-N class histograms lowers FID without quality gains; FID is "open to intentional or accidental manipulation" ([Kynkäänniemi et al.](https://arxiv.org/abs/2203.06026)). Also biased with sample size and assumes Gaussian features ([Jayasumana et al., CVPR 2024](https://arxiv.org/abs/2401.09603)). Landscapes are poorly represented in ImageNet's 1000 classes. **Do not use as a primary metric.**
- **KID** ([Bińkowski et al.](https://arxiv.org/abs/1801.01401)): unbiased MMD estimator, better at small sample counts, but same Inception features.
- **FD-DINOv2**: Stein et al. tested 17 metrics, found none correlated strongly with human realism judgments, and recommended replacing Inception with DINOv2 ViT-L/14 ([NeurIPS 2023](https://arxiv.org/abs/2306.04675)). A 2026 critique says FD-DINOv2 is better than FID but still conflates fidelity and coverage in one number ([arXiv 2611.40442](https://arxiv.org/pdf/2611.40442), UNVERIFIED, not read in full).
- **CMMD**: CLIP embeddings + Gaussian-kernel MMD; unbiased, no normality assumption, sample efficient, tracks progressive distortion where FID fails ([Jayasumana et al.](https://arxiv.org/abs/2401.09603)). No independent replication found. CLIP is semantic: it may score a "correct-looking scene with rendering artifacts" as fine.
- **Semantically aligned patch MMD (sKVD)**: Richter et al. compare VGG-16 feature distributions of *corresponding semantic patches*, because whole-image KID rewards matching common real-world layouts rather than realism ([Enhancing Photorealism Enhancement](https://arxiv.org/abs/2105.04619)). This is the closest published match to our need: "do our rock patches look like real rock patches at this distance".
- **Classifier two-sample test (C2ST)** ([Lopez-Paz & Oquab](https://arxiv.org/abs/1610.06545)): train a small probe (e.g. linear on frozen DINOv2 features) to tell renders from held-out photos; accuracy near 50% means indistinguishable. Directly answers M5 ("cannot reliably tell it from reality"). Must be retrained per evaluation, or agents will learn to fool a frozen probe.
- **LPIPS** ([Zhang et al.](https://arxiv.org/abs/1801.03924)), **DISTS** ([Ding et al.](https://arxiv.org/abs/2004.07728)), **DreamSim** ([Fu et al., NeurIPS 2023](https://arxiv.org/abs/2306.09344)): full-reference perceptual distances. DreamSim reports 96% agreement with humans on its own NIGHTS triplets and captures layout and semantics that LPIPS/DISTS miss; one independent study agreed ([arXiv 2406.08482](https://arxiv.org/pdf/2406.08482)). DISTS is designed to tolerate texture resampling, which fits comparing a procedural material against a photo crop of the same material.
- **FLIP / HDR-FLIP** ([NVIDIA](https://research.nvidia.com/publication/flip)): per-pixel perceived difference built for rendering research; authors recommend the error map, mean FLIP if one number is needed. Best tool for "real-time approximation vs offline reference" and golden-image diffs. Python package `flip-evaluator`.
- **No-reference IQA** (MUSIQ, TOPIQ, CLIP-IQA, all in [pyiqa](https://github.com/chaofengc/IQA-PyTorch)): trained on camera distortions (blur, noise, compression), not on "is this CG". Useful as artifact detectors (aliasing, noise, over-blur), trivially gamed by sharpening or contrast boosts. Guard metric only.

## 2. VLMs as judges

- MLLMs align with humans best on **pairwise** comparison and worst on absolute scoring and batch ranking ([MLLM-as-a-Judge](https://arxiv.org/abs/2402.04788)). Use pairwise only.
- **Position bias** is real and its direction is unstable across tasks even for one judge; measure repetition stability and position consistency before trusting a judge ([Judging the Judges](https://arxiv.org/abs/2406.07791)). Always query both orders.
- **Visual manipulation** inflates scores: e.g. text placed in the image sways LVLM judges ([FRAME](https://arxiv.org/abs/2505.15249)). Agents can and will find such levers. Self-preference bias in MLLMs is reported for captions (Philautia-Eval, UNVERIFIED for images).
- **Weak human correlation on image preference:** GenAI-Arena reports the best MLLM (GPT-4o) reached at most 0.22 Pearson correlation with human votes ([GenAI-Arena](https://arxiv.org/abs/2406.04485)). A 2026 follow-up claims a pairwise VLM protocol with Bradley-Terry aggregation fixes much of this ([GenArena](https://arxiv.org/abs/2602.06013), UNVERIFIED). A 2026 realism study using a VLM jury found the jury does not accept even real images 100% of the time, which sets a ceiling ([arXiv 2603.04325](https://arxiv.org/abs/2603.04325)).
- **Aggregation:** Bradley-Terry fit over all pairwise outcomes, not online Elo (Elo is order-dependent; GenAI-Arena notes Elo is biased by imbalance of easy vs hard games).
- **Robustness recipe:** blind (no filenames, no metadata, stripped EXIF, identical resolution, tone mapping, and JPEG quality for both sides), both orders, 3+ judges from different model families, fixed temperature and seeds where supported, a fixed versioned prompt, report agreement and abstentions, include real-vs-real and real-vs-render calibration pairs every batch (a judge that cannot pick the real photo over a known-bad render is excluded that batch). Use VLM output as a **non-regression check** and a tie-breaker, never as the primary climb target.

## 3. Physical correctness tests per layer

These are the backbone: deterministic, cheap, and grounded in measured data or reference solvers.

| Layer | Test | Reference | Notes / source |
|---|---|---|---|
| `atmosphere` | Sky radiance per (sun elevation, view direction, wavelength) RMSE; aerial-perspective transmittance vs distance | libRadtran (DISORT); Prague Sky Model fitted to libRadtran, incl. observer altitude and polarisation; Kider et al. measured skies | Bruneton's evaluation of 8 clear-sky models vs measurements and libRadtran ([arXiv 1612.04336](https://arxiv.org/abs/1612.04336), [code](https://github.com/ebruneton/clear-sky-models)); [Prague Sky Model](https://cgg.mff.cuni.cz/publications/prague-sky-model) (Wilkie et al. 2021; 280 to 2480 nm extension 2022). Run libRadtran once offline at Salt Lake altitude/aerosol; commit the tables. |
| `atmosphere`, `camera-optics` | HDR sky photo statistics (luminance gradient, sun/sky ratio, horizon color) | Laval HDR sky database (calibrated hemispherical HDR) | Licence and download terms not found (UNVERIFIED). |
| `materials` | **White furnace**: non-absorbing BRDF under uniform environment returns <= 1, and ~1 with multiple-scattering compensation; reciprocity; non-negativity | Analytic | Single-scattering GGX loses energy at high roughness; Kulla-Conty and Turquin compensation; EON passes furnace ([EON](https://arxiv.org/abs/2410.18026), [Turquin](https://blog.selfshadow.com/publications/turquin/ms_comp_final.pdf), [OpenPBR](https://arxiv.org/abs/2512.23696)). |
| `materials` (measured) | Rendered reflectance vs measured spectral reflectance of soils, rocks, leaves | Spectral libraries (e.g. USGS splib, UNVERIFIED which one fits best) | Compare albedo, not appearance. |
| `terrain` | Elevation RMSE, slope/aspect error, curvature spectrum vs lidar DEM at checkpoints; held-out tiles | Salt Lake County 2023 QL1 lidar, 0.5/1 m DEM, 10 cm RMSEz ([UGRC](https://gis.utah.gov/products/sgid/elevation/lidar/)); 3DEP | Below DEM resolution, procedural detail must not change the downsampled surface: test "downsample(render surface) == DEM within RMSEz". |
| `terrain-micro`, `geology` | Roughness power spectrum and fractal dimension vs lidar point clouds at fine scales | Lidar point clouds | Statistical, not pointwise. |
| `ecology` | Per-class cover fraction and confusion matrix vs map; ecotone position vs elevation/aspect | LANDFIRE EVT/BpS (30 m), NLCD | LANDFIRE uses error matrices for its own accuracy ([LANDFIRE PQCA](https://www.LANDFIRE.gov/documents/LANDFIRE_PQCA_Plan_V2.0.pdf)); map agreement itself is only 51 to 83% by region, so cap expectations. Use BpS (pre-settlement) for the humans-removed world. |
| B0 to B2 views | Top-down render vs Sentinel-2/Landsat/NAIP surface reflectance: per-band mean, histogram distance, NDVI distribution | Satellite imagery, evaluation only | Pixel-aligned at orthographic views, so FLIP/LPIPS usable after radiometric normalization. Never sampled as a texture. |
| `trees-*`, `shrubs`, `grass` | Fundamental sway frequency and damping vs allometry; drag/bending under steady wind | Conifer f ~ DBH/H^2 linear across 602 trees, damping < 0.05 ([Moore & Maguire 2004](https://link.springer.com/doi/10.1007/s00468-003-0295-6)); leaves lower frequency and damping, broadleaf poorly fit by cantilever model ([Jackson et al. 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6597771)) | Pull-and-release test in a headless physics scene. |
| `weather` (wind) | Turbulence spectrum and coherence of the wind field | Kaimal / von Karman spectra (IEC 61400-1), NREL TurbSim as reference generator ([TurbSim](https://www.nrel.gov/docs/fy09osti/46198.pdf)) | Extreme gusts occur more often than IEC models predict ([WES 2023](https://wes.copernicus.org/articles/8/1133/2023/)), so test spectrum, not extremes. |
| `sound` | Atmospheric absorption per octave vs ISO 9613-1 formula; distance attenuation vs ISO 9613-2; distributional realism vs field recordings | ISO 9613 (paid standard); recordings | FAD correlates with human ratings of environmental audio only with PANNs-WGM-LogMel embeddings (Spearman > 0.5), VGGish < 0.1 ([arXiv 2403.17508](https://arxiv.org/abs/2403.17508)). |
| `core-coords`, `procgen-core` | Determinism: same world coordinate + seed = bit-identical output across runs and zoom paths | Self | The Dive's "same blade of grass every time" is a hash test. |
| `lighting-gi`, all render layers | Real-time frame vs converged offline path-traced reference of the same scene: mean FLIP, LPIPS | Our own reference renderer | Separates "approximation error" from "model error". |
| all render layers | Temporal stability: frame-to-frame FLIP on static-camera sequences (shimmer, flicker, popping) | Self | Metric choice is our design (UNVERIFIED as best practice). |

## 4. Performance benchmarking methodology

- **Deterministic input:** recorded camera paths (spline + timestamps), fixed simulation clock (frame N always simulates t = N/100 s), fixed seeds, fixed resolution and upscaler mode, streaming caches either cold or warmed by a scripted pre-pass (state which, they are separate benchmarks).
- **Warmup:** discard warmup frames until clocks stabilize; NVIDIA's CUTLASS guidance observed GPU clocks oscillating for about the first 3 s and recommends separate warmup and verifying clocks during the measured loop ([CUTLASS methodology](https://docs.nvidia.com/cutlass/latest/media/docs/cpp/gemm_performance_measurement_methodology_guidelines.html)).
- **Fixed-frequency vs fixed-power:** fixed frequency for A/B efficiency comparisons, fixed power for "will it hold 100 FPS in reality"; log clocks, power, and temperature per frame either way (same source). Clock locking on a GeForce 4070 SUPER via `nvidia-smi --lock-gpu-clocks` is UNVERIFIED (needs root and driver support).
- **GPU timestamps per pass:** `vkCmdWriteTimestamp(2)` around each frame-graph pass, 64-bit results, scale by `timestampPeriod`, read back one or more frames later to avoid stalls, never `vkDeviceWaitIdle` in the measured loop ([Vulkan samples](https://docs.vulkan.org/samples/latest/samples/api/timestamp_queries/README.html)). Use `VK_EXT_calibrated_timestamps` to correlate with CPU. Per-pass GPU ms is what lets a layer own a budget line.
- **Statistics:** report p50/p95/p99 frame time (state the percentile method; [FrameView guide](https://images.nvidia.com/content/geforce/technologies/frameview/frameview-1-4-user-guide-web-version.pdf)) plus per-pass medians. Compare A vs B with **interleaved runs** (A B A B ... at least 5 each) and a rank test (Mann-Whitney U) or bootstrap CI on per-run medians. Chromium's Pinpoint uses Mann-Whitney/KS with Same/Different/Unknown verdicts and reruns on Unknown ([compare.go](https://skia.googlesource.com/buildbot/+/5e5efc5f8a30/pinpoint/go/compare/compare.go), UNVERIFIED as current behaviour).
- **Drift across many merges:** small per-PR regressions that each pass the noise gate add up. Run nightly change-point detection on main's history (E-Divisive, as MongoDB does in CI: [ICPE 2020](https://arxiv.org/abs/2003.00584); [Hunter/Apache Otava](https://arxiv.org/abs/2301.03034)), bisect, and file a task automatically.
- **Shared hardware:** one reference GPU, many agents. Perf runs take an exclusive GPU lock (a `flock` on the runner, or a queue service); nothing else may use the GPU during a perf run (check `nvidia-smi` for other processes, abort if present). Quality renders are deterministic offline frames and may run on any GPU, but image hashes can differ across GPU vendors and drivers, so golden images are pinned per (GPU model, driver version).

## 5. Prior art for automated optimization

- **AlphaEvolve** (DeepMind 2025): LLM-proposed code diffs + evolutionary database + automated evaluators; the evaluator is the whole game and the main limitation ([blog](https://deepmind.google/discover/blog/alphaevolve-a-gemini-powered-coding-agent-for-designing-advanced-algorithms/), [paper](https://arxiv.org/abs/2506.13131)). Google's docs recommend deterministic scoring in the harness (not LLM-delegated) and a large negative score for invalid programs ([evaluator patterns](https://docs.cloud.google.com/gemini/enterprise/docs/alphaevolve/developer-guide/evaluator-implementation-patterns)).
- **Open re-implementations:** OpenEvolve (MAP-Elites + islands), Sakana's ShinkaEvolve (Apache 2.0, island archive), CodeEvolve ([ShinkaEvolve](https://arxiv.org/abs/2509.19349), [CodeEvolve](https://arxiv.org/abs/2510.14150)). Quality-diversity (keeping varied good solutions, not just the best) matters for us: a "best FD-DINOv2" sky that is worse on physics should stay in the archive as a stepping stone, not on main.
- **Karpathy autoresearch** (March 2026): one editable file, fixed read-only eval, fixed 5-minute budget, single metric (val_bpb), keep or `git reset`, about 100 experiments overnight on one GPU ([repo](https://github.com/karpathy/autoresearch)). A community port notes run-to-run noise of about 0.03 bpb ([autoresearch-mlx](https://github.com/trevin-creator/autoresearch-mlx), UNVERIFIED), which is exactly why a noise floor must be measured.
- **Parallel Claude agents building a C compiler** (Anthropic 2026): 16 agents, lock files in `current_tasks/`, git as the arbiter, GCC as an oracle to bisect faults, CI so "new commits can't break existing code", harness output short and greppable, `--fast` 1% to 10% deterministic-per-agent sample. Key lesson: "the task verifier is nearly perfect, otherwise Claude will solve the wrong problem" ([post](https://www.anthropic.com/engineering/building-c-compiler)). Our analogue of GCC: libRadtran, lidar, offline path-traced reference.
- **GPU kernel optimization by LLMs** (KernelBench, CUDA Agent, KernelFoundry): strong results, but reward hacking (copying reference code, hardcoding outputs, skipping work) is the central documented problem; mitigations are speed-of-light bounds checks, permission isolation, private test sets ([KernelFoundry](https://arxiv.org/abs/2603.12440), [SOL-ExecBench](https://arxiv.org/abs/2603.19173)). No literature found on LLM optimization of GLSL/HLSL shaders specifically.
- **Inverse procedural modeling:** fitting procedural generator parameters to images with differentiable rendering or genetic search; trees are a main test case ([Garifullin et al.](https://arxiv.org/abs/2310.13373)). Relevant as a *parameter-tuning* inner loop (agents write the generator; an optimizer fits its parameters to measured statistics), with the fitting targets in the public set and the evaluation in the held-out set. No terrain-specific paper found.
- **Kaggle-style leaderboards:** public leaderboard on a public split, final ranking on a private split; Blum and Hardt's reusable holdout limits leaderboard overfitting ([via Stanford](https://aimslab.stanford.edu/papers/Truong2026StrategicEvaluation.pdf)). Direct template for our public/held-out split.

## 6. Bench design

`bench` is a headless binary (same engine, no window, offscreen swapchain) plus a Python scoring package. It is read-only to layer agents (CODEOWNERS: bench maintainers only).

```
bench/
  paths/            # golden camera paths (versioned, public)
    dive-orbit-to-grass.path      # The Dive, ~60 s, B0 -> B6
    dive-grass-to-orbit.path      # reverse; must reproduce identical geometry
    valley-flyover.path           # B2/B3, Wasatch front, lake glint
    twin-peaks-walk.path          # B3/B4, wind in grass
    macro-blade.path              # B5/B6
  scenes/<layer>/   # per-layer isolated scenes (sky-only, terrain-only, one tree in wind...)
  refs/public/      # photo sets + metadata (lat, lon, alt, time, heading, weather), physics tables
  refs/heldout/     # NOT in the repo: encrypted or on the eval server only
  physics/          # deterministic unit-style physics tests per layer
  score/            # metric implementations, pinned model weights + hashes
  budgets.toml      # per-pass GPU ms budgets
```

**Modes** (all print at most ~20 lines; full detail goes to `out/<run_id>/`):

| Mode | Runtime target | What it runs | Who uses it |
|---|---|---|---|
| `bench quick --layer X` | < 3 min | layer's physics tests, layer scenes at 50% res, deterministic 10% sample of public photo-matched views, perf smoke | agent inner loop |
| `bench full --layer X` | < 20 min | all of the above at full res, all public views, perf on golden paths with ABAB interleaving | before PR |
| `bench gate` | < 60 min | full on all layers + held-out cameras + held-out photos + VLM panel | merge queue, on the reference runner only |
| `bench nightly` | hours | everything + change-point detection + C2ST probe retrain + metric drift report | maintainers |

**Photo-matched views:** for each reference photo with known location, time, and heading, the bench renders the same viewpoint with the sun at the photo's timestamp and a weather preset matching the record (clear/haze/overcast). Camera pose is refined offline by aligning the photo's skyline to the DEM silhouette (a one-time data-pipeline job, UNVERIFIED feasibility at scale). Images then feed distributional and per-class metrics, never pixel metrics, since vegetation and weather will not match.

**Per-class patches:** a segmentation model (run once on photos; on renders, use the engine's own material/layer ID buffer, which is exact) yields sky, rock, soil, grass, shrub, tree, water, snow patches at banded distances (near/mid/far). Each layer's realism score uses only its own class patches. This is what makes layer scores independent enough for parallel work.

**Noise floor:** each metric's noise is measured once per bench version by (a) rendering twice (should be identical; if not, that is a determinism bug), (b) jittering camera by sub-meter offsets and sun by +/- 2 minutes, (c) bootstrap over reference images. `noise.json` stores a per-metric threshold (e.g. 2 sigma of the bootstrap). Perf noise is measured from repeated ABAB runs of unchanged main.

## 7. Scorecard schema

One JSON per run appended as a line to `out/scorecards.jsonl` the moment the run finishes (crash-safe); the PR bot renders the diff vs the main baseline.

```json
{
  "schema": "stw.scorecard/1",
  "run_id": "2026-12-10T14:03:22Z-a1b2c3",
  "git": {"commit": "a1b2c3d", "base": "9f8e7d6", "dirty": false},
  "task": {"id": "atmosphere-017", "layer": "atmosphere", "target_metric": "atmosphere.sky_radiance_rmse"},
  "bench": {"version": "0.4.0", "mode": "full", "refs_public": "refs-2026.12a", "weights_sha256": {"dinov2_vitl14": "...", "clip_vitl14": "..."}},
  "hardware": {"gpu": "RTX 4070 SUPER", "driver": "UNSET", "clock_mode": "fixed-power", "exclusive": true},
  "perf": {
    "resolution": [2560, 1440],
    "paths": {
      "dive-orbit-to-grass": {"frames": 6000, "p50_ms": 7.9, "p95_ms": 9.1, "p99_ms": 9.6, "max_ms": 14.2, "runs": 5},
      "valley-flyover": {"frames": 3000, "p50_ms": 6.8, "p95_ms": 8.0, "p99_ms": 8.7, "max_ms": 10.9, "runs": 5}
    },
    "passes_ms_p50": {"atmosphere": 0.62, "terrain": 1.40, "grass": 2.10, "clouds": 1.05},
    "vram_peak_mb": 9400
  },
  "physics": {
    "atmosphere.sky_radiance_rmse": {"value": 0.041, "unit": "rel", "threshold": 0.08, "pass": true},
    "materials.white_furnace_max_dev": {"value": 0.004, "threshold": 0.01, "pass": true},
    "terrain.dem_rmse_m": {"value": 0.11, "threshold": 0.15, "pass": true},
    "procgen.determinism_hash": {"value": "e3b0c4...", "expected": "e3b0c4...", "pass": true}
  },
  "realism": {
    "global.fd_dinov2": {"value": 412.3, "ci95": [398.1, 425.0], "noise": 9.0},
    "global.cmmd": {"value": 0.612, "ci95": [0.590, 0.633], "noise": 0.02},
    "sky.patch_kid_far": {"value": 0.0041, "ci95": [0.0036, 0.0047], "noise": 0.0004},
    "rock.patch_kid_mid": {"value": 0.0110, "ci95": [0.0098, 0.0121], "noise": 0.0009},
    "global.c2st_acc": {"value": 0.93, "noise": 0.02},
    "global.niqe_artifacts": {"value": 3.9, "noise": 0.1},
    "global.temporal_flicker_flip": {"value": 0.012, "noise": 0.001}
  },
  "reference": {"lighting.flip_vs_pathtraced": {"value": 0.071, "noise": 0.002}},
  "judges": null,
  "artifacts": {"dir": "out/2026-12-10T14:03:22Z-a1b2c3/", "contact_sheet": "contact.png"}
}
```

`judges` and held-out fields are filled only by `bench gate`, and agents see held-out results only as `pass`/`fail` per metric group, never per-image values.

## 8. Gating rules

Applied in order; first failure stops the merge.

1. **G0 Hygiene:** builds, unit tests pass, determinism hash unchanged unless the PR declares an intentional world change (which requires a maintainer label), bench files untouched (CODEOWNERS).
2. **G1 Perf (hard):** p99 frame time <= 10.0 ms on every golden path at the reference resolution, VRAM under budget. Per-layer pass time <= its line in `budgets.toml`; a layer may exceed its own line only if the PR also moves budget from another layer with that layer owner's approval. Additionally, no statistically significant regression (Mann-Whitney p < 0.01 and > 2% median) in any pass unless the task is explicitly a quality-for-perf trade within budget.
3. **G2 Physics (hard):** all physics tests pass their absolute thresholds; none of the target layer's physics metrics regress beyond noise.
4. **G3 Realism (soft-hard):** the task's target metric improves by more than its noise threshold (CI excludes the baseline). **Every other** realism, reference, and temporal metric is non-inferior: does not get worse by more than its noise threshold (Pareto rule). Held-out cameras and held-out photos must show the same direction as public ones; "public improves, held-out flat or worse" is rejected as overfitting.
5. **G4 Judges (non-regression):** blind pairwise VLM panel, PR vs main, on 40 held-out views, both orders, 3 judges from different families, Bradley-Terry fit. Reject if main is preferred with 95% confidence. A win is recorded but cannot by itself merge a PR.
6. **G5 Humans:** random 10% of merges, plus any PR whose target metric improves by more than 5x its typical step ("too good to be true"), plus any maturity promotion (M3 to M4) get a human look at the contact sheet and a short flythrough video. Humans can revert and add a regression test.

Merges go through a **merge queue** that re-runs `bench gate` on top of the latest main, because with many concurrent agents the baseline a PR was measured against is usually stale. Main is always green.

## 9. Agent loop

1. **Claim:** pick an open task from `tasks/<layer>/*.md` (each with target metric, scene, budget line, acceptance thresholds). Claim by committing `current_tasks/<task-id>.lock` (agent id, start time, expected duration) and pushing; a rejected push means someone else won, pick another. Stale locks (no commits in 24 h) are reclaimable.
2. **Branch:** `agent/<agent-id>/<task-id>` in its own git worktree or container. Read the layer's `README.md` contract and recent ADRs in `docs/adr/`.
3. **Inner loop (autoresearch style):** edit only files under `layers/<id>/` (enforced by CODEOWNERS + a path check in G0). Run `bench quick --layer <id>`. Keep the commit if the target improved beyond noise and nothing gated failed, else `git reset --hard HEAD~1`. Append every attempt to `layers/<id>/experiments.jsonl` (commit, hypothesis, scores, kept/reverted) so later agents do not repeat dead ends.
4. **Pre-submit:** `bench full --layer <id>` (queued for the exclusive GPU). If it passes locally, open a PR. The bot attaches the scorecard diff table (metric, base, new, delta, noise, verdict), contact sheet (render vs nearest reference photos per class), perf deltas per pass.
5. **Gate:** merge queue runs `bench gate`. On failure, the agent gets the failing group names (held-out failures are not itemized) and can iterate or abandon.
6. **Release:** on merge, delete the lock, update the layer scoreboard (`layers/<id>/SCOREBOARD.md`, generated from main's scorecards), and append a one-paragraph log entry. Any architecture-level choice (new pass, new data source, contract change) requires an ADR in `docs/adr/NNNN-title.md` (Context, Decision, Consequences, in the Nygard format) reviewed by a human.

**Contracts keep agents from colliding:** each layer exposes typed inputs/outputs (e.g. `atmosphere` provides transmittance and in-scatter LUTs; `terrain` provides height/normal queries by world coordinate) and has a contract test in `bench/physics`. Changing a contract is an ADR, not a task.

## 10. Anti-gaming rules

1. **Bench is read-only to climbers.** Metric code, reference sets, weights, thresholds, and camera paths are owned by maintainers; any PR touching `bench/` from a layer task is auto-rejected. (Sakana's exploit lived in the evaluation code.)
2. **Held-out everything:** held-out camera paths, held-out photo sets, held-out times of day and weather, stored off-repo; agents see aggregate pass/fail only, rate-limited (e.g. a few gate runs per task per day) to limit adaptive overfitting, as with Kaggle private leaderboards.
3. **Pareto gate, not a weighted sum.** One target metric up, every other metric non-inferior. Weighted sums let agents trade invisible regressions for visible gains.
4. **Perf is a hard constraint.** No quality gain buys budget overruns. This also blocks the cheapest hack: "render more samples".
5. **Physics before perception.** A change that improves FD-DINOv2 but breaks energy conservation or the DEM test fails. Physics references are much harder to fool than embeddings.
6. **No reference leakage.** Reference photos and satellite imagery never enter the runtime (enforce with a build check that the engine binary and data packs contain no files from `refs/`, and no network access at runtime or bench time). Procedural parameters fitted to photo statistics must be fitted on the public split only.
7. **Rotate and retrain:** C2ST probe retrained every gate run; embedding models for realism pinned per bench version but bench versions rotate (adding new backbones) so a hack tuned to one feature space shows up in another.
8. **Calibration items in every judge batch** (real vs real, real vs deliberately broken render) and no rendered text or overlays in judged images.
9. **Speed-of-light and sanity bounds** on perf: a pass that suddenly costs 0.01 ms is flagged (it probably stopped doing work), mirroring KernelBench mitigations.
10. **Human spot checks** with power to revert and to add the hack as a new regression test, so every discovered exploit permanently shrinks the attack surface.

## 11. Metric table (starter set)

| Metric | Measures | Layers | Pitfalls | Source |
|---|---|---|---|---|
| Sky radiance RMSE vs libRadtran / Prague | Physical sky correctness | atmosphere, celestial | Aerosol profile choice dominates; pick a Salt Lake climatology and freeze it | [Bruneton](https://arxiv.org/abs/1612.04336), [Prague](https://cgg.mff.cuni.cz/publications/prague-sky-model) |
| White furnace deviation | BRDF energy conservation | materials | Passes do not imply realism, only no gross error | [EON](https://arxiv.org/abs/2410.18026) |
| DEM RMSE / slope error | Terrain geometry fidelity | terrain | Lidar has its own 10 cm error; don't climb below it | [UGRC lidar](https://gis.utah.gov/products/sgid/elevation/lidar/) |
| Cover-fraction / confusion matrix vs LANDFIRE BpS | Vegetation placement | ecology | Map itself only 51 to 83% accurate | [LANDFIRE](https://www.LANDFIRE.gov/documents/LANDFIRE_PQCA_Plan_V2.0.pdf) |
| Sway frequency vs allometry | Wind-plant dynamics | trees, shrubs, grass | Broadleaf data thin | [Jackson 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6597771) |
| Per-class patch KID (sKVD-style) | Realism of each material vs photos at distance band | all visible layers | Needs good class masks on photos; VGG features dated (try DINOv2) | [Richter et al.](https://arxiv.org/abs/2105.04619) |
| FD-DINOv2 | Global distributional realism | global | Conflates fidelity and coverage; sample-size bias | [Stein et al.](https://arxiv.org/abs/2306.04675) |
| CMMD | Global distributional realism, sample efficient | global | CLIP is semantic, weak on low-level artifacts; no replication | [Jayasumana et al.](https://arxiv.org/abs/2401.09603) |
| C2ST probe accuracy | Distinguishability from photos (M5) | global, per class | Must retrain each run; probe capacity matters | [Lopez-Paz](https://arxiv.org/abs/1610.06545) |
| Mean FLIP vs path-traced reference | Real-time approximation error | lighting-gi, clouds, water | Reference renderer can share the same model bugs | [FLIP](https://research.nvidia.com/publication/flip) |
| LPIPS / DreamSim vs orthophoto | Top-down appearance (B0 to B2) | terrain, ecology, water-lakes | Needs radiometric normalization; season mismatch | [LPIPS](https://arxiv.org/abs/1801.03924), [DreamSim](https://arxiv.org/abs/2306.09344) |
| DISTS vs material photo crops | Texture statistics of a material | geology, soil, materials | Crops must match scale and lighting roughly | [DISTS](https://arxiv.org/abs/2004.07728) |
| MUSIQ / TOPIQ (NR-IQA) | Artifacts: noise, blur, aliasing | guard for all | Gamed by sharpening; trained on photo distortions | [pyiqa](https://github.com/chaofengc/IQA-PyTorch) |
| Temporal flicker (frame-to-frame FLIP, static cam) | Shimmer, popping | all | Our own design | n/a |
| FAD (PANNs embeddings) + ISO 9613 checks | Soundscape realism, propagation | sound | Embedding dependent; VGGish is poor | [arXiv 2403.17508](https://arxiv.org/abs/2403.17508) |
| VLM pairwise BT score | Holistic preference | global, maturity M4 | Position bias, visual hacks, weak human correlation | [GenAI-Arena](https://arxiv.org/abs/2406.04485), [Judging the Judges](https://arxiv.org/abs/2406.07791) |
| GPU p99 frame time + per-pass ms | Performance | all | Thermal drift, background GPU use | [Vulkan](https://docs.vulkan.org/samples/latest/samples/api/timestamp_queries/README.html), [CUTLASS](https://docs.nvidia.com/cutlass/latest/media/docs/cpp/gemm_performance_measurement_methodology_guidelines.html) |

**Start with these five:** (1) GPU p99 frame time + per-pass ms, (2) physics suite (sky radiance vs libRadtran, white furnace, DEM RMSE, determinism hash), (3) per-class patch KID on photo-matched views, (4) FD-DINOv2 plus CMMD as global guards, (5) mean FLIP vs offline path-traced reference. Add the VLM panel and C2ST once layers reach M3.

## 12. Open questions

1. **Reference photo sourcing and licensing.** We need thousands of geolocated, timestamped photos of undeveloped Salt Lake Valley terrain (mountains, benches, marsh) with no buildings in frame. Sources (own capture campaign, Mapillary CC-BY-SA, Flickr CC, agency archives) each have licence and bias issues. A dedicated capture with a calibrated camera (known response curve, RAW) would be far better for radiometric comparisons. Undecided.
2. **"Humans removed" vs photos with humans.** Real photos contain roads, houses, and non-native vegetation. Per-class patch metrics sidestep most of this; whole-image metrics need masking or careful photo selection.
3. **Camera model matching.** Real photos carry lens, exposure, sensor noise, and JPEG processing; renders must go through a matching virtual camera (`camera-optics`) before comparison, or metrics will reward faking camera artifacts. Where to draw that line is a design decision.
4. **Reference resolution and upscaler** for the 10 ms budget (1440p native? 4K with upscaling?) is not decided here; it changes every perf number. See [docs/HARDWARE.md](../HARDWARE.md).
5. **Metric validity for our domain.** None of the embedding metrics were validated on "CG landscape vs photo". A small human study (a few hundred blind 2AFC judgments) early on would tell us which metrics actually track human realism for our renders. Strongly recommended before agents climb any embedding metric at scale.
6. **Micro scale (B5/B6).** Microscope-scale references (stomata, cell structure) need microscopy images and different metrics; not covered here.
7. **Bench cost.** Full gate under 60 min on one GPU may not hold as layers multiply; a second reference GPU or sharding by layer will be needed.
8. **Clock locking on GeForce** and driver-version pinning on the reference runner need testing on the actual card.
