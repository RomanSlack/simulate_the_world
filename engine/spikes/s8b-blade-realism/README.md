# Spike S8b: hill-climbing the grass blade toward reality

Throwaway code, a standalone copy of [S8](../s8-blade-to-cells/README.md) (own `[workspace]`). Never imported by engine code. Task: [tasks/spikes/s8b-blade-realism-climb.md](../../tasks/spikes/s8b-blade-realism-climb.md). Every attempt, kept or reverted, is one line in [experiments.jsonl](experiments.jsonl).

**Question:** starting from S8 (zoom works, looks plastic at 30-300 um, shimmers below 10 mm, relief costs about 6 ms), can a measured climb make the blade more real, stable and cheap: realism score up, shimmer at least 5x below S8, relief main pass at most 3 ms p99?

**Answer (short):** partly. Realism score 0.583 to 0.598 (image term 0.571 to 0.602, mostly the SEM look), shimmer 9.0 to 6.9 by prefiltering (1.3x; 4.5 or 2.0x with TAA, which helps far and hurts close), main pass p99 7.66 to 5.75 ms by default and 4.77 ms with a visible normal shortcut. Neither the 5x shimmer target nor the 3 ms cost target was reached; the numbers say where the rest is.

## Rerun

```sh
cargo build --release
python3 score.py jobs                       # matched-scale job list from references.json
./attempt.sh <tag>                          # shared lock: micro renders, sheet frames, 1080p shimmer, anatomy grid, score
BIN=../../out/s8b/bin/<tag> /home/roman/simulate_the_world/tools/gpu-lock ./cost.sh <tag> 300 [--opt N] [--taa]
python3 score.py cost <tag>                 # main-pass p99 over full-clock frames
/home/roman/simulate_the_world/tools/gpu-lock ./profile.sh <bin> 0.56 "<args>" ...   # cost breakdown at one zoom point
python3 make_sheet.py <tag> out.jpg "title" # contact sheet (renders only)
python3 make_charts.py out.png              # score, shimmer, cost over attempts
```

Switches: `--opt N` (default 11 = 1 + 2 + 8; `--opt 0` is the S8 path; bits: 1 cell-free far sun shadow, 2 tighter march slope bound, 4 normals from the hit cell, 8 shadow samples reuse the hit cell), `--taa` (temporal accumulation, `--taa-gamma` clip width, `--taa-alpha` blend weight), `--halfres` (half-resolution march prepass, reverted), `--debug N` (1 no cells, 2 no prickles, 4 no sun shadow, 8 no specular, 16 flat normal; diagnostics only). Outputs go to `../../out/s8b/`.

The reference micrographs are fetched by hand from the URLs in [references.json](references.json) into `bench/references/heldout/micro/` (gitignored; set `STW_MICRO_REFS` to use another path). The engine never reads them; only `score.py` does.

## The metric: `micro/blade_realism_score`

`score = (A + I + T) / 3`, each part in [0, 1]. Cost is a separate gate, not part of the score.

**A, anatomy vs literature.** `anatomy` mode classifies a 2048 x 1024 um patch at 0.5 um with the same GPU code that renders it; `score.py` measures 11 statistics and scores each `exp(-d^2)`, where d is the distance outside the literature range in units of the range's log half-width (0 inside the range). Ranges, mostly *Festuca pratensis* adaxial (Dani and Kovacs 2011, Acta Biol. Szeged. 55:237): intercostal long cells 90-354 um long and 9.5-19 um wide, costal cells 108-185 x 4.5-5.9 um, interstomatal cells 41-84 um, stomatal complex 24-37 x 13-18 um, 32-94 stomata/mm2, 8-100 prickles/mm2, 2-4 stomatal files per intercostal zone, at least one cell between stomata in a file. Wall waviness amplitude has no measured literature value (searched: Ellis 1979 Bothalia 12:641 defines only qualitative classes), so it is judged by I, not A.

**I, image statistics vs reference micrographs.** 14 evaluation-only micrographs of Pooideae leaf epidermis (7 SEM, 7 light; wheat, Poa pratensis, Stipa, Deschampsia, Brachypodium, Hordeum, Avena; CC BY 4.0 or CC BY-SA 4.0; scale measured from scale bars, see the manifest). For each, the blade is rendered top-down at the reference's um per pixel at 3 positions (`micro` mode) in a fixed SEM look (secant-law yield, side detector with shadowing, cavities dark) or the S8 brightfield look. Both images go to luminance, are cropped to the common field (at most 768 px) and compared with three distances:
- radially averaged power spectrum on physical frequency (cycles/um), normalised to unit power, RMS of the log difference;
- luminance histogram after median/IQR normalisation (contrast and exposure are arbitrary in micrographs), 1D Wasserstein distance;
- oriented log-Gabor subband statistics (5 scales x 4 orientations, aligned to the dominant orientation, plus subband kurtosis), a Portilla-Simoncelli-style texture descriptor.

Each distance is turned into a score `min(1, d_ref / d_render)`, where `d_ref` is the median distance between two different real micrographs of the same kind. So 1.0 means "as close to this micrograph as another real specimen is". The task suggested LPIPS or SSIM; both compare pixel-aligned images and are meaningless between two different specimens (no registration exists between our cells and theirs), so the texture-statistics descriptor stands in for the perceptual term. The SEM and microscope looks are part of the instrument: they were frozen at baseline and not tuned during the climb.

**T, temporal stability.** `shimmer` mode: at 10, 4, 1.5, 0.6, 0.25 and 0.1 mm on the zoom path, the camera pans sideways 0.25 px per frame for 10 frames at 1080p. Shimmer is the RMS over pixels and frames of the temporal second difference of luminance (0-255): sub-pixel motion of well-filtered content is nearly linear in time, aliasing flickers. The same frames are rendered with 16 jittered samples per pixel (box filter) as a reference floor; `T = mean(min(1, floor / shimmer))`. The task target is the raw shimmer, 5x below S8.

**Cost.** `cost.sh`: 300 frames spread over the 1 m to 10 um zoom at 1920x1080, 3 reps per frame (min of reps 2-3), adaptive heater, `nvidia-smi` every 100 ms, only frames at P0 and at least 2,500 MHz counted; main-pass p99. Run under the exclusive `tools/gpu-lock`.

## Results (2026-12-10)

RTX 4070 SUPER, 1080p. Costs under the exclusive lock, 300 frames along the zoom, only frames at full clock; load average 16 to 50 from unrelated work, desktop in use. Every attempt with its hypothesis and numbers is in [experiments.jsonl](experiments.jsonl).

| step | change | score | A | I (SEM / LM) | shimmer | main p99 | verdict |
|---|---|---|---|---|---|---|---|
| base | S8 as-is | 0.583 | 0.997 | 0.571 (0.470 / 0.672) | 9.02 | 7.66 ms | baseline |
| c1 | per-seed hash streams computed once per pixel (bit-identical image) | | | | | 6.68 ms | kept |
| c2 | half-resolution march prepass | | | | | 7.19 ms | reverted (switch `--halfres`) |
| s1 | prickles fade 5-16 um/px instead of 15-45 | | | | 8.57 | | kept |
| s2 | sun-shadow penumbra at least 1.5 footprints | | | | 7.25 | | buggy, replaced by s2b |
| s3 | prickles fade 3-10 um/px | | | | 6.68 | | kept |
| r6 | costal walls 5 um apart, stomatal complex 34 x 11.4 um (literature ranges) | | 1.000 | | 6.77 | | kept |
| r6b | s1 + s2b (one-sided penumbra) + s3 + r6, clean | 0.588 | 1.000 | 0.574 (0.477 / 0.671) | 7.06 | | kept |
| r7 | long cells bulge as convex arches, walls in the valleys | 0.599 | 1.000 | 0.600 (0.522 / 0.678) | 7.08 | | kept |
| s4 | relief fades per cell where the cell is under 2 to 4 px wide; stomata fade 1.2-3 um/px | 0.598 | 1.000 | 0.602 (0.525 / 0.678) | 6.90 | 8.09 ms | kept |
| c3 | opts 1+2+8: cell-free far shadow, shadow reuses the hit cell, slope bound 1.5 (image MAD 0.2 to 0.7 at 1.6 mm) | | | | | 5.75 ms | kept, default |
| c3b | plus opt 4: normals from the hit cell (MAD 3.9, 13% of pixels > 8 levels) | | | | | 4.77 ms | switch `--opt 15`, not default |
| t1 | temporal accumulation (Halton jitter, reprojection, 3x3 clamp, blend 0.1) | | | | 4.52 | +0.1 ms | switch `--taa`, not default |
| t2 | TAA blend 0.05 instead of 0.1 (0.6 mm only) | | | | 6.63 at 0.6 mm (was 7.37) | | reverted: more lag, still worse than no TAA |
| r8 | weaker, irregular wall waves (amplitude modulated along the wall) | | | 0.598 (0.524 / 0.671) | | | reverted |

Shimmer per distance (1080p, 10 / 4 / 1.5 / 0.6 / 0.25 / 0.1 mm), with the 16-sample floor of the same content:

| | 10 | 4 | 1.5 | 0.6 | 0.25 | 0.1 | mean |
|---|---|---|---|---|---|---|---|
| base | 13.5 | 16.9 | 10.2 | 6.0 | 4.4 | 3.1 | 9.02 |
| s4 (prefilter only) | 5.3 | 14.1 | 10.1 | 5.7 | 4.0 | 2.2 | 6.90 |
| s4 + TAA | 1.5 | 4.0 | 6.9 | 7.3 | 4.7 | 2.6 | 4.52 |
| 16-sample floor (s4) | 1.3 | 2.3 | 1.9 | 1.1 | 0.7 | 0.4 | 1.28 |

Findings:
- **Realism moved a little, and mostly in the SEM look.** Arched long cells (r7) gave the largest single gain (I_sem +0.045): in SEM images grass long cells read as rounded ridges with walls in the grooves, not flat plates with raised walls. Literature-fitted dimensions (r6) fixed the two anatomy statistics that were out of range. The brightfield look barely moved (0.672 to 0.678), as expected: it sees walls, not relief.
- **Shimmer: prefiltering bought 1.3x, TAA 2.0x; the target was 5x.** Most of the remaining aliasing at 1.5 to 4 mm comes from prickles, ribs and their shadows (debug attribution at 4 mm: removing cells only lowers 14.1 to 12.3). The 16-sample floor (1.28) means even perfect antialiasing per frame would leave the 1-sample image about 1.3; the target of 1.8 needs either temporal accumulation that works at close range, or prefiltering of prickle and rib shadows. TAA made 0.6 to 0.1 mm worse: sub-pixel jitter on resolved, high-contrast cell walls leaves a residual about sqrt(a / (2 - a)) of the jitter variance (0.23 at a = 0.1), and widening the clamp to 2 sd did not help (7.16). A slower blend (0.05) cut 0.6 mm shimmer only 10% while the error against the 16-sample image rose 16%. Close range needs no jitter, or jitter scaled with the footprint, rather than a different blend.
- **Cost: the realism steps made the march more expensive (6.68 to 8.09 ms) and the opts brought it to 4.77 ms, not 3.** A profile at 1.6 mm before the opts: sun shadow about 3.6 ms, normal 1.7, march 2.9. The cheap far shadow alone (opt 1) takes 7.87 to 4.54 ms there with a nearly identical image (MAD 0.3). Normals from the hit cell (opt 4) save another 0.6 to 1 ms but change the image visibly (MAD 3.9, 13% of pixels differ by more than 8 levels at 1.6 mm: sharper one-sided normals next to walls).
- **The half-resolution prepass was slower**, because the conservative back-off near silhouettes left most of the march, and the extra pass costs more than it saved.
- **A shadow bug looked like realism.** The first footprint-wide penumbra (s2) half-occluded every contact point and darkened relief frames by 10 to 14 levels. I rose because darker renders matched the references better. It was caught through an unrelated brightness shift; s2b fixes it. Mean luminance is now checked on every attempt.
- **Determinism:** the cell layout is still a pure integer function; the GPU/CPU classification grid (1,048,576 points at 0.5 um) has 1 mismatch after r6 (a point exactly on a wall where f32 rounding differs), 0 before. Image hash after c1 unchanged (f289566e70f63125); new hash after r6. TAA makes frames depend on history, so a determinism hash must be taken with `--taa` off or after a fixed warm-up.

## What the score cannot capture

- **Sunlit appearance.** I compares geometry and anatomy through two microscope looks (SEM, brightfield) because those are the only licensed references with a known scale. The image the Dive actually shows, a sunlit blade with a translucent epidermis, wax bloom and subsurface light, is not scored at all. Colour is discarded (luminance only).
- **The instrument is ours.** The SEM look is a simple secant-law model with one side detector, not an electron-beam simulation; the brightfield look blurs one surface. A real SEM has charging, edge brightening of thin features and depth of field; prints and peels have bubbles, stain and debris. These differences cap I below 1 for reasons unrelated to the blade. Both looks were frozen at baseline so the climb could not tune the instrument toward the references.
- **Few references, mixed sources.** 14 crops from 9 sources, mostly abaxial or unknown side, several species, while the blade models an adaxial *Festuca*-like surface. Six light micrographs are surface prints, not peels. Two scales are uncertain (Brachypodium SEM about +-25%, oat print 7.6%). `d_ref` (the spread between real micrographs) is a median over 21 pairs per kind and is itself noisy.
- **Statistics, not structure.** Power spectrum, histogram and oriented subband energies say nothing about whether a stoma looks like a stoma, whether walls meet correctly, or whether a prickle is hooked. A render with the right texture statistics and wrong anatomy would score well; A only partly guards against that.
- **A saturates.** The baseline already met the literature ranges (A = 0.997), so A barely moves. Wall waviness, cell bulge height, cuticle thickness and blade thickness have no measured literature value we could find; they are judged only by eye and by I.
- **T rewards keeping aliasing-prone detail.** T is shimmer relative to the 16-sample floor of the same content; prefiltering lowers both, so a fade that kills shimmer can leave T unchanged. The raw shimmer number is the honest target, and it is reported separately.
- **Ghosting is not in the shimmer metric.** A slow sideways pan does not stress temporal accumulation (no disocclusion, no fast zoom); TAA ghosting along the real zoom path is only checked by eye.

## Verdict

**Keep the S8 architecture; the climb found real but small gains, and showed where the large ones are.**

- Realism: arched cells and literature dimensions are worth keeping in the plant layers. The score does not see what most separates the blade from a photo (wax, translucency, colour); scoring that needs sunlit references with known scale, which we do not have. Do not climb I further with geometry tweaks alone: two of the last three tries (r6b's apparent gain, r8) were noise or losses.
- Shimmer: the remaining shimmer at 1.5 to 10 mm is prickles, ribs and their shadows, at 0.1 to 0.6 mm cell walls at about 2 to 5x the 16-sample floor. Next: prefilter prickle and rib shadows (analytic occlusion of a cone and a ridge instead of a marched shadow), and TAA with jitter faded out where the cell footprint is several pixels. TAA as built is the right tool only beyond about 1.5 mm.
- Cost: 5.75 ms default is still about twice a plausible B6 slice. The shadow was the largest cost and opt 1 shows it can be cut almost for free; the march (2.9 ms at 1.6 mm) is next: a per-tile max-height bound instead of the global slope bound, and stopping the march for cells under 2 px wide (they are faded out anyway after s4).
- Process: GPU queue time dominated this spike (hours of waiting behind long shared holds and chained exclusive runs). Batch renders into one shared hold, as `attempt.sh` should now do.
