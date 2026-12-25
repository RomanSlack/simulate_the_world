# ADR 0164: A small reconstruction network in the `render.taau` slot, trained only on our own frames

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** render-core (owner of `render.taau`), apps/stw, camera budget (post 0.7 ms), hardware tiers

## Context

`render.taau` (ADR 0024) mixes this frame's 3 x 3 samples with the reprojected history by fixed rules: a weight of 0.1 to 0.4 that depends on screen speed, and a clip box of one standard deviation. Thin grass, twigs and far crowns are the case those rules handle worst: a blade narrower than a pixel is missed by most frames, so the box clips it out of the history. swarm/scout-antialias showed the limit of tuning: a wider box near rest was 13% closer to the reference on grass, but it also kept single sparks on far skylines, so it is off.

Direction 1 of `docs/research/08-ai-and-hardware-acceleration-direction.md` proposes to learn such rules from our own converged frames.

## Decision (proposed)

1. **What it does.** A 17,484 parameter convolutional network (70 KB as f32) predicts 11 weights per pixel. The output pixel is the softmax-weighted mean of the nine jittered samples around it, the reprojected history, and the same history clipped as `render.taau` does. It starts training from `render.taau`'s own weights. It cannot produce a colour that is not a mix of what the engine drew: reconstruction, not generation.
2. **Inputs** are the ones `render.taau` already reads: `color.hdr`, `vis.depth`, `vis.motion`, the cameras and the history, plus a per-pixel count of samples held by the history. Normals and albedo are not used: no single pass publishes them for terrain, plants and water together.
3. **Training data comes only from the engine.** Inputs are jittered frames of short camera moves (rest, cut, walk, strafe, pan, turn, stop). The target is the last camera of each move, 32 frames to settle and the mean of 64 jittered frames in linear light. No photo and no pretrained weight is involved.
4. **Off by default**, behind `STW_NEURAL=weights.bin`. Without the variable nothing is created. It needs a size that is a multiple of 4.
5. **Weights** are data, not source. They are rebuilt with the commands below (seed 164) and are not in git until a human accepts this ADR.

```sh
STW_REMOTE_WT=/root/wt tools/remote bench/neural/capture.sh /root/neural/data2
python3 bench/neural/recon.py train /root/neural/data2 /root/neural/run-s --minutes 5   # resumes from last.pt
python3 bench/neural/recon.py eval  /root/neural/data2 /root/neural/run-s/last.pt /root/neural/eval-s
```

Training is not bit-reproducible: it runs for a time, not a step count, on a shared GPU. The weights file is therefore the thing to version, with its hash.

## Results

See the end of this file.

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
