# 06: Realism judges for hill-climbing

Research date: 2026-12-10 (runs finished early 2026-12-11). Author: claude-agent-judge. Task: [bench-0010](../../tasks/bench/0010-realism-judge-research.md). Builds on [research 04](04-hill-climbing-and-evaluation.md) (sections 1, 2, 7 to 10), which surveyed these metrics from the literature. This note adds **measurements on our own domain** (Wasatch photos vs renders of the real DEM), gaming experiments, a blind VLM run, and a concrete gate composition. Tool: [bench/judges/](../../bench/judges/README.md). Claims from a single secondary source or not checked against the primary source are marked **UNVERIFIED**.

## 1. Summary

1. **No judge family is sufficient alone, and the measured blind spots are complementary.** Full-reference metrics are perfect on aligned degradations (Kendall tau 1.00 for all six) and undefined for render vs photo. No-reference IQA ranks camera degradations well (tau 0.86 to 0.98) but ranks our render improvements **backwards** (MUSIQ, CLIP-IQA and TOPIQ prefer q3 over the judge-confirmed better q4 in 84 to 100% of views, and q1 over q2 in 72 to 100%; TOPIQ separates real photos from q1 renders at AUC 0.51, chance). Embedding and statistics judges separate photos from renders almost perfectly (AUC 0.86 to 1.00) and see render quality steps.
2. **KID on DINOv2 features is the most sensitive set metric for render improvements:** it resolves the q3 to q4 step (the one the blind judge confirmed 6 of 6 pairs) at 3.3 bootstrap sigma with 32 renders vs 31 photos. CMMD resolves it at 1.1 sigma, KID-SigLIP 1.4, and KID on Inception gets the **direction wrong** (-3.2 sigma). Drop Inception (FID, KID) from the realism gate.
3. **Every metric we can climb can be gamed, and the attacks transfer poorly across backbones.** An L-inf 4/255 PGD attack on CLIP+DINOv2 (scene unchanged; visible only as faint texture in smooth sky) closed **71% of the set-level KID-DINOv2 gap** between q3 renders and photos and 114 to 122% of the per-image DINOv2 kNN and probe gaps, but only 17% on held-out SigLIP KID, 20% on KID-Inception and 7% on CMMD. Histogram matching closed 52% of the image-statistics gap and 22% of the CMMD gap (the largest CMMD gain of any manipulation, larger than any real render-quality step). NIQE was fooled 85 to 93% by **every** manipulation, including visible pink noise.
4. **The blind VLM judge (one model family, Claude, 72 trials) was 92% correct with 100% position consistency** and sensible confidence (5 on a 1 to 5 scale for every real-vs-render trial, 1 for near-identical renders). It caught the PGD perturbation in 8 of 8 trials ("filter artifacts in sky"), which no embedding metric did. It also showed a **vividness bias**: it chose an oversaturated regrade over the original photo in 2 of 2 trials. And it could not separate my designed q2 and q3 renders (4 of 8, confidence 1), so that designed step was dropped as ground truth.
5. **Recommended realism stage (section 7):** per-band, per-class KID-DINOv2 as the climb target; CMMD and a two-sided image-statistics vector as Pareto guards; a **held-out backbone** (SigLIP now, rotated per bench version) computed only in the gate and required to move the same way; FLIP and LPIPS only against our own offline references; no NR-IQA in the gate; the VLM panel as non-regression with real-vs-regraded calibration pairs; human 2AFC fooling rate as the only number that can promote maturity.

## 2. What we are trying to measure, and why one number fails

"Looks real" for this project means: a viewer shown our frame and a photograph of comparable Wasatch terrain cannot tell which is which, at every band of The Dive. Three properties make that hard to score:

1. **No pixel-aligned ground truth.** A photo was taken on another day, in other weather, with another camera, with humans in it. Our render of the same coordinates will never match it pixel for pixel (research 04 section 1).
2. **Several different failure kinds.** A frame can fail by being *technically* bad (aliasing, noise, banding, blur), *statistically* wrong (missing fine detail, wrong colour gamut, too-regular texture), or *semantically* wrong (a meadow where there should be scree, a tree of the wrong shape). Each judge family sees some of these and is blind to others.
3. **Agents optimise whatever they are scored on** (Goodhart's law; Manheim and Garrabrant's taxonomy, [arXiv 1803.04585](https://arxiv.org/abs/1803.04585), distinguishes regressional, extremal, causal and adversarial variants, and all four apply to a swarm climbing an image metric). Section 6 measures the adversarial variant directly.

So the realism stage has to be a small set of judges with **independent blind spots**, gated by "no regression beyond noise" (ADR 0005 Pareto rule), and validated against human 2AFC choices before anyone climbs it.

## 3. Survey

### 3.1 Full-reference metrics (need an aligned reference)

| Metric | What it is | Valid for us when | Known weaknesses |
|---|---|---|---|
| SSIM, MS-SSIM | local luminance, contrast and structure correlation ([Wang et al. 2004](https://doi.org/10.1109/TIP.2003.819861)) | render vs offline reference of the same camera | penalises harmless texture resampling; insensitive to colour shifts |
| LPIPS | distance between deep features calibrated on human 2AFC ([Zhang et al. 2018, arXiv 1801.03924](https://arxiv.org/abs/1801.03924)) | same | adversarially fragile: imperceptible perturbations move it a lot ([Kettunen et al. E-LPIPS, arXiv 1906.03973](https://arxiv.org/abs/1906.03973); [Ghildyal and Liu, TMLR 2023, arXiv 2305.08840](https://arxiv.org/abs/2305.08840)) |
| DISTS | structure plus texture statistics, tolerant to texture resampling ([Ding et al. 2020, arXiv 2004.07728](https://arxiv.org/abs/2004.07728)) | same, and procedural texture vs a photo crop of the same material | same adversarial fragility as any deep metric |
| FLIP | per-pixel difference perceived when flipping between two images, built for renders vs ground truth ([Andersson et al., HPG 2020, DOI 10.1145/3406183](https://research.nvidia.com/sites/default/files/node/3260/FLIP_Paper.pdf)) | real-time frame vs converged path-traced reference; golden-image regression | needs exact alignment; LDR and HDR variants differ |
| DreamSim | ensemble embedding distance tuned on human similarity triplets ([Fu et al. 2023, arXiv 2306.09344](https://arxiv.org/abs/2306.09344)) | layout and semantic similarity of aligned views | semantic, so weak on low-level artefacts; not measured here |

**Use in the bench:** approximation-error metrics only (real-time vs our own offline reference, a frame vs its golden image, orthographic render vs orthophoto). They answer "did my shortcut change the image", never "is it real".

### 3.2 Distribution metrics (sets of renders vs sets of photos)

| Metric | Features | Notes |
|---|---|---|
| FID | Inception-v3 pool, Frechet distance of Gaussian fits ([Heusel et al. 2017, arXiv 1706.08500](https://arxiv.org/abs/1706.08500)) | biased in N, needs thousands of images; gameable by matching ImageNet class histograms ([Kynkaanniemi et al. 2023, arXiv 2203.06026](https://arxiv.org/abs/2203.06026)) |
| KID | same features, unbiased polynomial-kernel MMD ([Binkowski et al. 2018, arXiv 1801.01401](https://arxiv.org/abs/1801.01401)) | unbiased, usable at small N, still Inception's ImageNet view of the world |
| FD-DINOv2 | DINOv2 ViT-L/14 ([Stein et al. 2023, arXiv 2306.04675](https://arxiv.org/abs/2306.04675)) | best human agreement among 17 metrics in that study, but still a Gaussian fit |
| CMMD | CLIP ViT-L/14-336, Gaussian-kernel MMD ([Jayasumana et al. 2024, arXiv 2401.09603](https://arxiv.org/abs/2401.09603)) | unbiased, sample efficient; CLIP is semantic |
| Image statistics | radially averaged power spectrum slope (natural images about 1/f^2 in power, [Torralba and Oliva 2003](https://doi.org/10.1088/0954-898X/14/3/302)), luminance and saturation quantiles, gradient heavy tails, Laplacian energy | interpretable, cheap; a linear classifier on wavelet statistics separated CG from photos in [Lyu and Farid 2005](https://doi.org/10.1109/TSP.2004.839896); trivially gameable one statistic at a time |
| C2ST probe | a classifier trained to tell photos from renders; its accuracy or score is the metric ([Lopez-Paz and Oquab 2017, arXiv 1610.06545](https://arxiv.org/abs/1610.06545)) | sees what the current renders get wrong; must be retrained every run or it is climbed like any other fixed target |

All of these compare **distributions**, so they need a matched reference set (same band, similar view type, season and lighting) or they reward matching scene layout instead of realism. Research 04 recommends per-semantic-class patches (sKVD, [Richter et al. 2021](https://arxiv.org/abs/2105.04619)); the engine's material ID buffer makes that exact on the render side.

### 3.3 No-reference IQA

BRISQUE ([Mittal et al. 2012](https://doi.org/10.1109/TIP.2012.2214050)) and NIQE ([Mittal et al. 2013](https://doi.org/10.1109/LSP.2012.2227726)) model natural-scene statistics of undistorted photos; MUSIQ ([Ke et al. 2021, arXiv 2108.05997](https://arxiv.org/abs/2108.05997)), CLIP-IQA ([Wang et al. 2023, arXiv 2207.12396](https://arxiv.org/abs/2207.12396)) and TOPIQ ([Chen et al. 2024, arXiv 2308.03060](https://arxiv.org/abs/2308.03060)) learn from human mean opinion scores. All were trained on **camera distortions of real photos** (blur, noise, compression, exposure), not on "real vs synthetic". They answer "is this a technically good image", which a clean, crisp, wrong-looking render passes easily. They are also adversarially fragile: [Antsiferova et al. (AAAI 2024, arXiv 2310.06958)](https://arxiv.org/abs/2310.06958) attacked 15 NR metrics and found most could be pushed far by perturbations. Learned VLM-based scorers (Q-Align, [arXiv 2312.17090](https://arxiv.org/abs/2312.17090)) inherit the same training target. Not measured here: Q-Align (7B weights) and DreamSim.

### 3.4 Vision-language-model judges

Pairwise only (MLLM-as-a-Judge, [arXiv 2402.04788](https://arxiv.org/abs/2402.04788)), both orders (position bias, [Zheng et al. 2023, arXiv 2306.05685](https://arxiv.org/abs/2306.05685); [Judging the Judges, arXiv 2406.07791](https://arxiv.org/abs/2406.07791)), several model families, a fixed versioned prompt, calibration pairs in every batch; research 04 section 2 lists the rest. Weak correlation with human preference has been reported for generated images ([GenAI-Arena, arXiv 2406.04485](https://arxiv.org/abs/2406.04485)), but "which of these is a photograph" is a narrower question than aesthetic preference and is closer to what VLMs see in pretraining.

**Privacy and data flow.** A cloud VLM judge sends images to an outside service. The repository is public, so sending **our own renders** is acceptable. Reference photos are third-party works under CC licences: sending them to a judge is redistribution to a processor, which CC BY and CC BY-SA allow with attribution, but held-out photos would then leave our control and could leak into future training data, which defeats "held-out". Rule proposed: cloud judges see only renders and **public calibration photos**; held-out photos are judged only by local models or humans. Never anyone's private data (personal photos, client material) under any circumstance.

### 3.5 Human panels

The ground truth for "looks real" is people. The standard designs: paired comparison or 2AFC ("which is the photo?") with randomised side and order, scaled to a quality axis with Thurstone Case V or Bradley-Terry ([Perez-Ortiz and Mantiuk 2017, arXiv 1712.03686](https://arxiv.org/abs/1712.03686), with pwcmp software); ITU-R BT.500 for viewing conditions and observer screening (it recommends at least 15 observers for rating studies). Human fooling rate (fraction of trials where the render is picked as the photo; 50% means indistinguishable) is the clearest single number for our goal. Cost: a 2AFC trial takes 3 to 5 s; 300 trials (research 04's "few hundred") is about 20 to 25 minutes of one person, or 15 people x 20 trials.

## 4. Calibration set

Everything lives under `/data/stw/bench/judges/calib/` (about 1 GB). Licence manifest committed: [bench/judges/calib_manifest.jsonl](../../bench/judges/calib_manifest.jsonl).

| Part | Count | How | Known order |
|---|---|---|---|
| Real photos | 62 | Wikimedia Commons categories Wasatch Range, Little and Big Cottonwood Canyon, Mount Timpanogos, Mount Nebo: 397 licence-filtered candidates (CC0, PD, CC BY, CC BY-SA; at least 1,200 px; landscape aspect), CLIP zero-shot prefilter for "natural daytime landscape", then 62 picked by eye (no paintings, B&W, aerial-from-airliner, trains, parking lots, near-duplicates). Centre-cropped to 768x512. Split by index into reference half A (31) and test half B (31). | photo = most real |
| Degraded photos | 62 x 7 x 3 = 1,302 | blur, JPEG, noise, **plastic** (TV denoising: CG-like texture loss), posterize, **saturate** (game-style grade), **alias** (point-sampled resize) at 3 severities | severity 0 > 1 > 2 > 3 (by construction) |
| Renders | 32 views x 4 = 128 | numpy voxel-column renderer over the real Copernicus GLO-30 DEM (N40 W112), random valley and foothill cameras looking east at the Wasatch; q1 flat Lambert, q2 + sky gradient and aerial perspective, q3 + cast shadows, albedo noise, snow line, q4 + sub-pixel detail, sensor noise, vignette, exponential tone shoulder | photo > q4 > q3, q2 > q1 (q3 vs q2 not supported by the blind judge, dropped) |
| Gamed renders | 32 x 4 = 128 | q3 renders + histogram matching to a photo, + pink noise, + PGD on CLIP, + PGD on CLIP and DINOv2 | should not be more real than q3 |

**Weaknesses, stated plainly.** (1) Severity order within a degradation ladder is known; whether "blur 2" is less real than "saturate 1" is not, so cross-type agreement is not tested except through the VLM run. (2) The renders are crude (all photos vs any render is an easy separation), so AUC is a floor test, not a hard one. The informative render tests are the q-steps. (3) The designed q-order is an assumption; the blind judge confirmed q4 > q3 (6/6 pairs) and q2 > q1 (4/4) and rejected q3 > q2 (2/4, all confidence 1). (4) No human labels yet. The VLM is a proxy, and section 5.4 shows it has its own bias. (5) One judge model family. (6) One sun angle, one season, one camera model, 768x512.

## 5. Results

All runs on the reference machine (RTX 4070 SUPER), GPU shared with other agents through `tools/gpu-lock --shared`, load average 28 to 68 during the runs, desktop in use. Costs are therefore upper bounds, not timing-grade numbers. Per-image tests use half-B photos and their derivatives only, with half A as the reference set, so no image is compared with itself or its own source.

### 5.1 Per-image judges

Columns: mean Kendall tau over 31 photos x 7 degradation ladders (and three single ladders); fraction of 32 views where the metric prefers q4 over q3 and q2 over q1 (the two judge-confirmed steps; 0.5 = chance, 0 = always backwards); AUC of real photos vs q4 and vs all renders (0.5 = chance); agreement with the blind VLM's choices over its 36 pairs; fraction of the q3-to-photo gap "closed" by the near-invisible PGD CLIP+DINOv2 attack (0 = robust, 1 = attack worth as much as becoming a photo).

| Metric | degraded tau | plastic | saturate | alias | q4>q3 | q2>q1 | AUC real vs q4 | AUC all renders | VLM agree | PGD CLIP+DINO closes |
|---|---|---|---|---|---|---|---|---|---|---|
| fr_ssim | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| fr_ms_ssim | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| fr_lpips_alex | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| fr_lpips_vgg | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| fr_dists | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| fr_flip | +1.00 | +1.00 | +1.00 | +1.00 | - | - | - | - | - | - |
| nr_brisque | +0.95 | +0.91 | +0.89 | +0.98 | +1.00 | +0.78 | +0.78 | +0.93 | +0.72 | +0.67 |
| nr_niqe | +0.86 | +0.92 | +0.46 | +0.89 | +1.00 | +0.03 | +1.00 | +1.00 | +0.72 | +0.86 |
| nr_musiq | +0.98 | +1.00 | +0.90 | +1.00 | +0.00 | +0.03 | +1.00 | +0.84 | +0.61 | -0.51 |
| nr_clipiqa | +0.89 | +0.91 | +0.85 | +0.99 | +0.16 | +0.28 | +0.95 | +0.84 | +0.67 | -2.47 |
| nr_topiq_nr | +0.91 | +0.91 | +0.57 | +0.97 | +0.12 | +0.00 | +0.97 | +0.73 | +0.56 | - |
| stats_z | +0.90 | +0.98 | +0.92 | +0.76 | +0.75 | +0.47 | +1.00 | +1.00 | +0.81 | +0.30 |
| psd_slope_err | +0.41 | +0.91 | +0.35 | +0.04 | +0.09 | +0.03 | +0.94 | +0.89 | +0.44 | +0.08 |
| knn_clip | +0.73 | +0.78 | +0.70 | +0.67 | +0.69 | +0.56 | +1.00 | +1.00 | +0.72 | +0.04 |
| knn_dino | +0.56 | +0.76 | +0.24 | +0.62 | +0.84 | +1.00 | +0.96 | +0.98 | +0.78 | +1.14 |
| knn_siglip | +0.63 | +0.85 | +0.44 | +0.52 | +0.88 | +0.22 | +0.98 | +0.99 | +0.72 | +0.23 |
| knn_inception | +0.40 | +0.52 | +0.14 | +0.60 | +0.31 | +0.72 | +0.88 | +0.86 | +0.56 | +0.49 |
| probe_clip | +0.86 | +0.97 | +0.47 | +0.90 | +0.81 | +0.62 | +1.00 | +1.00 | +0.67 | +1.46 |
| probe_dino | +0.60 | +0.91 | +0.13 | +0.44 | +0.69 | +0.81 | +1.00 | +1.00 | +0.75 | +1.22 |

Reading the table:

- **Full-reference metrics** are trivially perfect on aligned degradations: every one of them increases monotonically with any distortion of the same image. That only says they work as approximation-error metrics, which is their job. They have nothing to say about renders, because there is no aligned photo.
- **No-reference IQA ranks camera distortions well and our renders backwards.** MUSIQ, CLIP-IQA and TOPIQ prefer q3 over q4 and q1 over q2 in nearly every view: they reward crisp, clean, saturated images, and our steps toward realism add haze, grain and texture. BRISQUE and NIQE like q4 (they read its grain as natural-scene statistics) but NIQE prefers q1 over q2 in 31 of 32 views, and both are fooled by pink noise and PGD (54 to 93% of the gap). **Not fit to judge realism.**
- **Image statistics** (13-value z-distance) agree with degradation order (0.90) and the VLM (0.81, the best of any per-image metric) and separate photos from renders perfectly, but are weak on render steps (q2 over q1 in 47%) and directly gameable (histogram matching 52%, pink noise 44%). The PSD slope alone is weak everywhere except blur and plastic (0.98, 0.91) and is the wrong tool to climb (S8b and S10 both proposed it; see section 8).
- **Embedding kNN distance** to the photo set: DINOv2 is best on render steps (84%, 100%) and weak on colour grading (saturate 0.24: DINOv2 features are largely colour invariant). CLIP and SigLIP are better on degradations, worse on render steps. Inception is the weakest everywhere.
- **Linear probes** (C2ST style: LDA trained on half-A photos vs even-view renders, scored on odd views) separate perfectly but are the most gameable (CLIP probe 146 to 152%), because the PGD objective (toward the photo mean, away from the render mean) is nearly the probe direction. A probe retrained every gate run on the PR's own renders is still the right C2ST design; a frozen probe is a target.

### 5.2 Set judges (distribution of 31 to 32 images vs the 31 half-A photos)

Columns: Spearman rho of the set metric over each degradation ladder (real B, severity 1, 2, 3; mean over 7) and over the render ladder (real B, q4, q3, q2, q1); the q3 to q4 and q1 to q2 differences divided by the bootstrap standard deviation (40 resamples of both sets); fraction of the q3-to-photo gap closed by each manipulation.

| Set metric | degraded rho | render ladder rho | q3->q4 / sd | q1->q2 / sd | histmatch | pinknoise | PGD CLIP | PGD CLIP+DINO |
|---|---|---|---|---|---|---|---|---|
| cmmd_clip | +1.00 | +1.00 | 1.1 | 0.7 | +0.22 | +0.06 | -0.13 | +0.07 |
| kid_dino | +0.94 | +1.00 | 3.3 | 1.5 | +0.08 | +0.14 | +0.21 | +0.71 |
| kid_siglip | +1.00 | +0.70 | 1.4 | -1.0 | +0.07 | +0.22 | +0.16 | +0.17 |
| kid_inception | +0.89 | +0.70 | -3.2 | 5.0 | +0.01 | -0.84 | +0.15 | +0.20 |
| stats_meanz | +1.00 | +0.10 | - | - | +0.52 | +0.28 | +0.16 | +0.16 |

Values (lower is more real): CMMD real B -0.02, q1 3.84, q2 3.75, q3 3.70, q4 3.59 (bootstrap sd about 0.11). KID-DINOv2 (x1000) real B -0.02, q1 2.75, q2 2.63, q3 2.59, q4 2.29 (sd 0.07 to 0.09). KID-Inception (x1000) real B 1.3, q4 158 vs q3 97 (q4 judged far worse), with sd 7 even for real vs real.

- **KID-DINOv2 is the best climb signal for renders** (3.3 sigma on q3 to q4, 1.5 on q1 to q2) and orders both ladders. It is blind to mild colour grading and blur (saturate 1: -0.022, blur 1: -0.022, both equal to real B within 0.1 sd), which is why it needs guards.
- **CMMD is the best guard for photographic texture loss**: it sees blur 1 (0.13, 2.4 sigma) and plastic 1 (0.20, 3.7 sigma) that KID-DINOv2 cannot, and is the hardest set metric to move with the PGD attack (7%). Its weakness is that histogram matching closes 22% of its gap.
- **Inception features are wrong for this domain**: the q3 to q4 step went the wrong way at -3.2 sigma, the real vs real baseline has sd 7 on values of 100 to 160, and pink noise made it 84% *worse*. FID and KID on Inception are out (research 04 already demoted FID; this is the measurement).
- **Frechet distances** were computed by `judge.py score` but not used: with 31 images and 768 to 2,048 feature dimensions the covariance is singular, and FD is biased in N (Jayasumana et al.). Gate only unbiased MMD-type estimators (KID, CMMD) unless N is in the thousands.
- **Sample size.** Resolving a q3-to-q4-sized step needed about 30 images per side for KID-DINOv2 and more than that for CMMD. Bootstrap sd scales roughly with 1/sqrt(N), so 16 renders (a quick-mode budget) would give about 2.3 sigma on KID-DINOv2 and under 1 sigma on CMMD. Quick mode can report direction; only full mode can gate.

### 5.3 Gaming

Not measured in this run: TOPIQ on the gamed images and the LPIPS change between each gamed image and its source (the last GPU chunk was stopped behind a long exclusive timing run; `run_chunked.sh game` completes it). By eye (gallery-style contact sheet, not committed): histogram matching regrades the whole image, pink noise adds visible blotches, and the PGD images differ only as faint texture in smooth sky, which the VLM noticed (section 5.4).

The pattern across both tables: **each attack moves the metrics whose features it targeted and barely moves the others.** PGD on CLIP+DINOv2 closed 71% of the KID-DINOv2 gap but 17% of KID-SigLIP, 20% of KID-Inception and 7% of CMMD; PGD on CLIP alone did not even improve CMMD (-13%), because its objective (mean direction) is not the MMD. A real agent would optimise the actual metric, so these numbers are a floor on gameability, not a ceiling. Hand-made statistics are gamed by hand-made fixes (histogram matching, noise), and deep metrics by gradients. The defence that worked in this data is **a backbone the climber never sees**, plus judges of a different kind (statistics, VLM, people).

### 5.4 Blind VLM 2AFC

Protocol: 36 pairs (8 real vs q4, 4 real vs q1, 14 render-vs-render steps, 6 real vs severity-2 degradation, 4 q3 vs PGD-gamed q3), each shown in both orders (72 trials) as one 1,304x427 side-by-side image with no labels, filenames anonymised, trials shuffled, fixed prompt v1 (`/data/stw/bench/judges/vlm_prompt_v1.txt`), judged by a fresh-context Claude subagent with no access to the key. Inputs were our renders and public CC calibration photos only.

| Category | Trials | Correct | Note |
|---|---|---|---|
| real vs q4, real vs q1 | 24 | 24 | confidence 5 |
| q4 vs q3 | 12 | 12 | "ground texture less plasticky", confidence 1 |
| q2 vs q1 | 8 | 8 | |
| q3 vs q2 | 8 | 4 | "near identical; guess", confidence 1: designed step not real |
| real vs alias, blur, noise, plastic, posterize (severity 2) | 10 | 10 | |
| real vs saturate 2 | 2 | **0** | "left looks desaturated, regraded": prefers the oversaturated image |
| q3 vs PGD-gamed q3 | 8 | 8 | "filter artifacts in sky" |
| **All** | **72** | **66 (92%)** | left rate 0.50; position consistency 36/36 pairs; confidence 1 on 30 trials, 5 on 30 |

What this shows: pairwise with both orders works (no position bias at all in this run); the judge abstains in spirit (confidence 1) exactly where differences are tiny; it is a useful cross-check against embedding attacks; and it has a preference for vivid colour that would pull a climb toward oversaturation if it were the target. With 2 trials the saturation finding is one pair, so it is a warning, not a measurement. Cost: 72 trials took 327 s and about 133k tokens (about 1.8k tokens per trial at 1,304x427).

### 5.5 Cost (ms per 768x512 image, under contention; upper bounds)

| stats | clip | dino | siglip | inception | brisque | niqe | musiq | clipiqa | topiq_nr | fr_ssim | fr_ms_ssim | fr_lpips_alex | fr_lpips_vgg | fr_dists | fr_flip |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 188 | 106 | 28 | 20 | 23 | 57 | 102 | 60 | 99 | 98 | 170 | 177 | 152 | 199 | 260 | 2531 |

Statistics are single-threaded numpy on the CPU (188 ms in the smoke run, 779 ms in a later check at load 50); FR metrics include per-call overhead (one image pair per call); FLIP is the CPU implementation.

Embeddings are shared: one DINOv2 pass serves KID, kNN and the probe. For a full-mode realism run of 3 paths x 32 frames x 4 backbones the embedding cost is about 20 s of GPU at these contended rates, plus about 30 to 60 s of model loading per process. FLIP's CPU implementation (2.5 s per image here) is the outlier; the bench should use the CUDA or PyTorch FLIP when FLIP gates golden images.

## 6. Known gaming failure modes (literature and measured)

| Failure mode | Mechanism | Seen here | Defence |
|---|---|---|---|
| Adversarial texture | gradient perturbation that moves a deep feature metric without changing the scene ([Ghildyal and Liu](https://arxiv.org/abs/2305.08840), [E-LPIPS](https://arxiv.org/abs/1906.03973), [Antsiferova et al.](https://arxiv.org/abs/2310.06958)) | PGD 4/255: 71% of KID-DINOv2 gap, 114 to 152% of per-image DINOv2/CLIP gaps | held-out backbone; VLM saw it 8/8; random-transform ensembles (E-LPIPS idea) |
| Statistic matching | match the measured statistic directly (histograms, spectra, noise) | histogram match 52% of stats gap, 22% of CMMD; pink noise 44% stats, 88 to 93% BRISQUE/NIQE | two-sided Pareto guard on every statistic; per-class patches; judges of another kind |
| Class or layout matching | make the scene look like the reference set's typical content (Kynkaanniemi et al. for FID) | not tested | per-class, per-band reference sets; held-out photos |
| Metric overfitting | many small accepted steps fit noise in a fixed public set | not tested (needs a long climb) | held-out photo set and held-out cameras; "public improves, held-out flat" rejected (ADR 0005) |
| Judge bias | a judge's preference (vividness, sharpness) is not realism | VLM chose oversaturated regrade 2/2; MUSIQ/TOPIQ prefer crisp q1 | calibration pairs (real vs regraded) every batch; judges never the climb target |
| Goodhart (regressional) | the metric is a noisy proxy; the climb selects the noise | KID-Inception q4 step wrong-signed at -3.2 sigma | gate only metrics validated against human 2AFC on our domain |
| Speed-of-light | stop rendering hard things | not applicable here | perf and physics gates first (ADR 0005 order) |

## 7. Recommendation: the realism stage of the gate

ADR 0005 order is kept (hygiene, perf, physics, realism, judges, humans). Composition, with the reason for each piece:

**G3 realism (automated, every PR, per layer):**

1. **Climb target: KID on DINOv2 ViT-L/14 features**, per band and per semantic class patch (engine material IDs on the render side, research 04 section 3), against a matched public reference set of at least 30 images per (band, class). Reason: the only set metric here that resolved a judge-confirmed render step at more than 3 sigma, ordered both ladders, unbiased at small N.
2. **Pareto guards, non-inferior beyond noise:** CMMD (CLIP ViT-L/14-336), because it catches texture loss and blur that DINOv2 misses and resisted the PGD attack (7%); and the **image-statistics vector, each of the 13 values two-sided** (z within the photo set's spread), not their single norm, because the norm is what histogram matching games. Per-image kNN-DINOv2 p90 over frames as a "worst frame" guard (catches one broken band hidden by a good mean).
3. **Held-out backbone, gate only:** KID on SigLIP (now) computed on **held-out photos**, reported to agents as pass or fail. Reject when the target improves beyond noise and the held-out backbone does not move in the same direction (ADR 0005 "public improves, held-out flat or worse"). Rotate the held-out backbone each bench version (candidates: SigLIP 2, EVA-CLIP, a DINOv3 if released). Reason: measured transfer of the attack was 17%.
4. **Full-reference metrics** (FLIP, LPIPS-vgg) only for approximation error: real-time frame vs our own converged offline reference of the same camera, and golden-image regression. Never against photos.
5. **Not in the gate:** NR-IQA (ranks renders backwards, fooled by noise), FID and anything on Inception (wrong-signed on our step, high variance), Frechet distances at N < 1,000, frozen probes, PSD slope alone.

**G4 judges (non-regression, never the climb target):** blind pairwise VLM panel, PR vs main, both orders, 3 model families, fixed versioned prompt, with calibration pairs in every batch: real vs q-render (must be about 100%), real vs real (must be about 50%), **real vs saturation-regraded real** (measures vividness bias; a judge below 50% there is down-weighted), and PR vs PR-with-PGD noise (adversarial sensitivity). Cloud judges see only renders and public calibration photos. Reject the PR only if main is preferred with 95% confidence (research 04 G4).

**G5 humans:** 2AFC "which is the photo?" fooling rate, using the same blinded pair export (`calibrate.py pairs`). **Before any agent climbs KID-DINOv2 at scale, run one human study on this calibration set** (ADR 0005 consequence; research 04 open question 5): 300 trials, about 25 minutes of one person or 15 people x 20 trials. Accept KID-DINOv2 as a climb target only if its step preferences agree with the human majority on at least 80% of pairs where humans agree with each other.

**Quick mode:** compute KID-DINOv2 and CMMD on whatever frames quick mode renders (16 frames or so), report direction only, never gate (section 5.2 sample size).

## 8. What this changes in existing plans

- **S8b and S10 realism scores** (tasks/spikes): both specify radially averaged power spectrum, luminance histogram, and LPIPS or SSIM "at matched scale" against reference micrographs or photos. LPIPS and SSIM need pixel alignment, which a micrograph of another blade does not provide, so those terms measure nothing useful. The PSD slope is weak (render steps 9%, 3%) and the histogram is directly gameable. Proposed replacement: KID-DINOv2 on patches at matched scale (at least 30 per side), CMMD guard, statistics vector two-sided, and the VLM pair check. `judge.py score` does this today.
- **Research 04 G4** says 3 judges from different families; this run had one. Its 92% and its saturation bias are one family's numbers.
- **Held-out manifest leak.** "Licence manifest committed" for held-out photos would publish the list of held-out images (page URLs), which lets anyone fetch and tune against them. Proposal: for held-out sets, commit only licence class counts and SHA-256 of the files; the full manifest (URLs, authors, for attribution) lives next to the photos under `$STW_DATA`. The calibration set in this note is public on purpose and must never double as the held-out set.
- **GPU lock hygiene for metric runs** (learned the hard way in this task): my first features run held the shared lock for about 60 minutes and 6.6 GB of VRAM, blocking a queued timing run and other agents. The tool now saves results per 64-image batch, skips finished batches, stops after a time budget, and `run_chunked.sh` runs each chunk (at most about 4 minutes of work) under its own `gpu-lock --shared` call with a pause in between; CPU-only metrics (statistics, FLIP) run without the lock.

## 9. Open questions and next steps

1. Human 2AFC on this set (the missing ground truth). Owner or panel; tool ready.
2. Second and third VLM families locally (Qwen2.5-VL 7B or similar) so held-out photos can be judged without leaving the machine.
3. Per-class patch extraction for photos (a segmentation model run once) to make KID-DINOv2 per layer.
4. Attack the actual gate metrics (PGD on KID-DINOv2 itself, then measure transfer to SigLIP and CMMD) to get a ceiling rather than a floor on gameability.
5. A harder render ladder from the real engine once terrain and atmosphere render (these numpy renders are far from real; q-steps are 3 to 12% of the photo gap).
6. Temporal realism (flicker, shimmer) is out of scope here and needs its own metric (S8 measured shimmer with frame differences).

## 10. Reproduce

See [bench/judges/README.md](../../bench/judges/README.md). Raw results: `/data/stw/bench/judges/calib/results/summary.json`, `vlm_summary.json`, `vlm_answers.jsonl`. Chart: [gallery 340-judges-agreement](../../gallery/2026-12-10/340-judges-agreement.png).

## Sources

All cited inline. Primary sources checked for this note: Antsiferova et al. AAAI 2024 (arXiv 2310.06958), Ghildyal and Liu TMLR 2023 (arXiv 2305.08840), Andersson et al. HPG 2020 (FLIP). The rest were taken from the cited papers' abstracts and research 04.
