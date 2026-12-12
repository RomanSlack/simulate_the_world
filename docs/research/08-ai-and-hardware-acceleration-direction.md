# AI and hardware acceleration for realism (direction, 2026-12-11)

The owner wants to pursue "RTX mode or something custom, using AI to get more realism from less". This note splits that into concrete directions, says how each fits or conflicts with the project's rules, and orders them. None is accepted yet; each has a spike task.

## What the reference GPU has that we do not use

The RTX 4070 SUPER has RT cores (hardware ray tracing) and tensor cores (fast small matrix math for neural networks). Today `apps/stw` uses neither: everything is raster plus compute shaders. That is the "less" we are leaving on the table.

## Directions, best fit first

| # | Direction | What it buys | Fit with our rules | Main risk |
|---|---|---|---|---|
| 1 | **Neural reconstruction trained on our own references**: render cheap (fewer samples, lower resolution, sparse cloud march) and let a small network reconstruct the expensive result, trained on our path-traced references (clouds-0003, lighting-gi-0003 Mitsuba, S16-style offline renders) | Clouds, shadows, GI and ground detail at a fraction of their cost; directly attacks every over-budget item in docs/STATUS.md | Good: the truth is our own physics references, no photos in the engine; continuous outputs only (determinism rule 3 allows tolerance); must keep scale consistency and pass the pop gate | Temporal flicker and ghosting; network cost on the 4070; generalising beyond the training views |
| 2 | **Neural materials** (in the spirit of NVIDIA "Real-Time Neural Appearance Models", Zeltner et al. 2024, and neural texture compression, Vaidyanathan et al. 2023): learn ADR 0018's procedural material stack into tiny per-material networks evaluated with tensor cores | The "hyper-optimised texture system": rich layered rock, soil, bark, leaf appearance at a cost close to one texture fetch | Good: trained on our own procedural functions, so still code-generated (rule 1); prefiltering by footprint can be trained in (ADR 0010) | wgpu does not expose tensor cores (cooperative matrices / vectors); needs Vulkan interop or waiting for wgpu |
| 3 | **Hardware ray tracing** (wgpu's experimental ray query, or Vulkan interop) for sun shadows from trees and rocks, sky occlusion and later GI | Correct shadows and contact for millions of instances without the cascade and horizon tricks | Good | wgpu ray tracing is experimental; acceleration structure build cost for streamed terrain and vegetation |
| 4 | **Neural radiance caching** (Müller et al. 2021): a network learns the indirect light field online while flying | Multi-bounce light in valleys and forests at real-time cost | Good, but the network state depends on flight history, so it must stay within a stated tolerance and never drive discrete decisions | Online training cost and stability |
| 5 | **Vendor upscaling and denoising** (DLSS super resolution and Ray Reconstruction through NVIDIA Streamline) | Render at about half resolution with near-native sharpness; a mature denoiser | Acceptable as an optional hardware tier (`hardware-tiers`), never as the only path: NVIDIA-only, closed, not reachable through wgpu without native interop | Lock-in; frame generation would make "100 FPS" mean interpolated frames, which we should not count |
| 6 | **Generative photo enhancement** (image-to-image, as in Richter et al. 2021 "Enhancing Photorealism Enhancement" on GTA V) | The biggest single jump in "looks like a photo" | **Conflicts**: the network is trained on photos, so photo content enters the engine (rule 1 allows photos for evaluation only), it can invent detail that breaks scale consistency (rule 4) and flicker between frames; earlier we rejected AI images as ground truth | Needs an owner decision and an ADR before any engine use; can still be a research spike and an evaluation tool |

## Recommended order

1. Spike `ai-0001`: neural reconstruction for one over-budget pass (clouds first: march 1 in 4 pixels or 1/4 the steps, reconstruct with a small network trained on the full-quality clouds-0006/0010 output and clouds-0003 references), measured on the 4070 SUPER against the clouds budget, temporal_err and the pop gate.
2. Spike `ai-0002`: tensor-core access from our stack (wgpu-hal Vulkan interop or Slang cooperative vectors) with a tiny MLP per pixel, to learn the real per-pixel cost on the 4070 SUPER. Directions 2 and 4 depend on it.
3. Spike `ai-0003`: hardware ray query in wgpu for sun visibility of rocks (terrain-micro) and trees.
4. Generative enhancement: on 2026-12-12 the owner chose to explore it as a state-to-pixels finishing pass. See [09-state-to-pixels-neural-renderer.md](09-state-to-pixels-neural-renderer.md) and task `ai-0004` (offline first; engine use still needs an ADR).

## How we would know this direction is wrong

- Reconstruction cannot beat simply running the pass at lower quality on the same budget (same FLIP and temporal error for less cost).
- Network inference per pixel on the 4070 SUPER costs more than the shading it replaces.
- Learned output breaks scale consistency or the pop gate in ways the training cannot fix.
