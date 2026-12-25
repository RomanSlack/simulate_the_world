# ADR 0164: A small reconstruction network in the `render.taau` slot, trained only on our own frames

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** render-core (owner of `render.taau`), apps/stw, camera budget (post 0.7 ms), hardware tiers

## Context

`render.taau` (ADR 0024) mixes this frame's 3 x 3 samples with the reprojected history by fixed rules: a weight of 0.1 to 0.4 that depends on screen speed, and a clip box of one standard deviation. Thin grass, twigs and far crowns are the case those rules handle worst: a blade narrower than a pixel is missed by most frames, so the box clips it out of the history. swarm/scout-antialias showed the limit of tuning: a wider box near rest was 13% closer to the reference on grass, but it also kept single sparks on far skylines, so it is off.

Direction 1 of `docs/research/08-ai-and-hardware-acceleration-direction.md` proposes to learn such rules from our own converged frames.

## Decision (proposed: keep it as an experiment behind a flag, do not adopt)

1. **What it does.** A 17,484 parameter convolutional network (70 KB as f32) predicts 11 weights per pixel. The output pixel is the softmax-weighted mean of the nine jittered samples around it, the reprojected history, and the same history clipped as `render.taau` does. It starts training from `render.taau`'s own weights. It cannot produce a colour that is not a mix of what the engine drew: reconstruction, not generation.
2. **Inputs** are the ones `render.taau` already reads: `color.hdr`, `vis.depth`, `vis.motion`, the cameras and the history, plus a per-pixel count of samples held by the history. Normals and albedo are not used: no single pass publishes them for terrain, plants and water together.
3. **Training data comes only from the engine.** Inputs are jittered frames of short camera moves (rest, cut, walk, strafe, pan, turn, stop). The target is the last camera of each move, 32 frames to settle and the mean of 64 jittered frames in linear light. No photo and no pretrained weight is involved.
4. **Off by default**, behind `STW_NEURAL=weights.bin`. Without the variable nothing is created. It needs a size that is a multiple of 4. The branch was built on the swarm branch of 00:05; since then `render.taau` also publishes its output texture, so `Recon` must do the same before this can merge.
5. **Weights** are data, not source. They are rebuilt with the commands below (seed 164) and are not in git until a human accepts this ADR.

```sh
STW_REMOTE_WT=/root/wt tools/remote bench/neural/capture.sh /root/neural/data4
python3 bench/neural/recon.py train /root/neural/data4 /root/neural/run5 --minutes 5   # twice: it resumes from last.pt
python3 bench/neural/recon.py eval  /root/neural/data4 /root/neural/run5/last.pt /root/neural/eval5 --tuned 0.1,0.7,1.0,3.0
```

Training is not bit-reproducible: it runs for a time, not a step count, on a shared GPU. The weights file is therefore the thing to version, with its hash.


## Results (2026-12-25, pod 3)

**Recommendation: do not adopt the network now. Try two new numbers for `render.taau` first.** Retuning brings most of the gain for no GPU time.

31 training moves (owner, ownerground, near1, valleytrees, vv014) and 15 held-out moves (near2: 280 m away, another heading; lowsun: the owner's place with another heading and light; blancheshore: another place). Scores are for the last frame of each move, in display levels (0 to 255), leaving out a border whose history the replay cannot see. "Flicker" is the change between two frames that reprojection does not explain, in levels. It also rewards blur, so read it together with "sharp" (edge strength against the reference, 1 is equal).

| Held out, 15 moves | PSNR dB | error | sharp | flicker | GPU time |
|---|---|---|---|---|---|
| this frame alone, filtered | 35.6 | 2.95 | 0.82 | 4.59 | |
| `render.taau` today (0.1, 0.4, 1.0, 24) | 34.5 | 3.42 | 0.60 | 1.40 | 0.07 ms |
| `render.taau` retuned (0.1, 0.7, 1.0, 3) | 36.4 | 2.69 | 0.72 | 2.31 | same pass |
| network | 36.7 | 2.57 | 0.77 | 2.71 | 4.1 ms |
| network, temporal loss 0.8 | 36.5 | 2.66 | 0.76 | 2.08 | 4.1 ms |

| PSNR / flicker by move | today | retuned | network | network, temporal 0.8 |
|---|---|---|---|---|
| walk, strafe, pan, turn (8) | 33.9 / 0.96 | 36.5 / 2.34 | 36.6 / 2.32 | 36.6 / 1.87 |
| 4 frames after stopping (3) | 32.9 / 0.89 | 35.5 / 1.76 | 35.5 / 2.00 | 35.0 / 1.49 |
| 4 frames after a cut (3) | 35.0 / 3.48 | 35.1 / 3.48 | 36.0 / 5.01 | 35.6 / 3.64 |
| rest (1) | 42.9 / 0.19 | 42.9 / 0.19 | 43.4 / 1.09 | 43.8 / 0.80 |

- **`render.taau` smears while walking.** Its error is then larger than that of the single frame. The weight of the new frame reaches 0.4 only at 24 px per frame; a walk moves far less over most of the picture (reasoned, not measured), so it stays near 0.1 and the history is resampled about ten times. The retune (`STW_TAA=0.1,0.7,1.0,3.0`) was chosen on every third training move, not on the held-out ones. It is the corner of the small grid, so the best value may lie further out.
- **Blind review** (6 pairs of still crops, two held-out walks, judged against the 64-sample frame): network over today 2 of 2, retuned over today 2 of 2, network against retuned 1 to 1. The reviewers asked for frames in motion, which they did not get.
- **What the network adds over the retune** is about 1 dB in the first frames after a cut, and less flicker while moving with the stronger temporal loss. At rest it flickers 4 to 6 times more than `render.taau`.
- **Cost.** 3,040 multiply-adds per pixel, p50 4.11 ms for `neural.recon` against 0.067 ms for `render.taau`, both on a shared RTX 4090, so indicative only. The slot has 0.3 ms. Not measured on the 4070 SUPER. The compute shader reads its weights as f32 from a storage buffer; half floats and cooperative vectors are the path to a real budget.
- **The shader is right.** The engine's result equals the torch network to 0.005 levels mean, 0.044 p99 (`recon.py parity`, one cut at the owner pose). The torch copy of `render.taau` equals the engine to 0.03 to 0.09 levels mean.

Limits: one season and dry weather, a 960 x 540 window in the lower middle of 1080p, about 10 minutes of training (15 for the second model), 24 of the 31 training moves in its first half. Flicker has no reference value: nobody measured what the converged frames themselves would score.

**A trap for the next reader.** The first data set was worthless: the pass that copies the input only read `color.hdr`, the frame graph runs pure readers after all writers, and so the "input" was the TAA result. The network then copied one candidate and equalled TAA to every digit. `recon.py check` now fails on that.

Weights, logs, scores: `$STW_DATA/neural/2026-12-25/` (652 KB). sha256 of `run5-weights.bin` (network) `c4ee0849...`, `run6-weights.bin` (temporal 0.8) `aee9e352...`.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Tune `render.taau`'s four numbers on the same captures | Measured beside the network as the fair rival (`recon.py tune`), because it costs nothing at run time |
| Network that outputs colour directly | Can invent detail, and a small one blurs; needs far more data |
| Half resolution input with upscaling | The larger speed win, and the next step: it needs `render_scale` below 1, which no pass supports yet |
| DLSS or other vendor upscalers | Closed, trained on other people's images, not reachable through wgpu (research note 08, direction 5) |

## Consequences

A learned pass must be retrained when the jitter, the filter or the look of thin plants changes a lot. `bench/neural/recon.py check` compares the torch copy of `render.taau` with the engine, and `parity` compares the shader with the torch network, so a drift between the twins shows up as a number.

## How we would know we were wrong

- On held-out places it does not beat both `render.taau` and its best tuning, in error and in flicker.
- Blind reviewers prefer `render.taau` at 100% crops.
- It costs more on the 4070 SUPER than the 0.3 ms slot plus what the frame can spare.
- It keeps sparks or ghosts that `render.taau` clips away.
