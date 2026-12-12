# State to pixels: a learned renderer on a persistent world state (owner direction, 2026-12-12)

The owner wants to explore this direction. Status: **exploration**, not accepted for the engine. Using it in the engine needs an ADR, because it touches hard rule 1 (photos only for evaluation). This note records the idea, the critique, and how we would test it.

## The idea, in the owner's words

> "I am trying to get to the point where a model can be trained on the higher level data output of a persistent state, then translate what the world should look like from that state into pixels. Almost like diffusion for a visual environment, as the biggest issue with world models right now is persistence ... I want a persistent 3D world."

> "A lot of the work is already done by others, for example we can map very precisely how a grouping of pine trees will populate a specific valley at a specific point on earth. So you just combine all those rules, then train a model to take that and output pixels in real time."

The owner also expects a large optimization win: a learned pass could replace much of today's expensive hand-built shading.

## The model as the shader (owner clarification, 2026-12-12)

> "Instead of passing the calculations or the state into the shader we pass it into the ML model to output pixels."

Two forms, with different costs and limits:

| Form | Input | Learns | Cannot see | Cost |
|---|---|---|---|---|
| Per-pixel neural shader (neural materials, Zeltner et al. 2024) | that pixel's state: position, normal, view and sun direction, cover ids, measured albedo, plus shadow, sky visibility and haze computed as usual | the local appearance function (today's hand-written noise and BRDF stacks) | anything non-local; shadows, occlusion and haze must still be computed and passed in | close to a texture fetch, with tensor cores |
| Whole-frame image model (Richter et al. 2021) | the screen G-buffer | local look plus screen-space context | off-screen occluders and history; tends to flicker | tens of ms at 1080p today |

The optimization the owner expects lives mainly in the first form. Much of our frame is spent evaluating hand-written procedural stacks per pixel (rock material: 5 noise terms, 0.13 to 0.29 ms on the L40S; grass, bark and soil similar). A tiny network can approximate such a stack for less. Light transport (visibility, shadows, the atmosphere integral, the cloud march) is still computed and fed in as inputs. Clouds, the largest cost, are the reconstruction case (`ai-0001`).

Two ways to train, which can be combined:

1. **Distillation:** train on our own full-quality procedural output. It is rule-safe, and the win is speed.
2. **Photo fine-tuning:** train on matched photos. The win is realism, and it needs the ADR.

Gate before any of it: `ai-0002`. Checked 2026-12-12: wgpu 31 has `EXPERIMENTAL_COOPERATIVE_MATRIX`, but only 8x8 f32 tiles; NVIDIA's Vulkan exposes f16 at larger sizes, so on the 4070 SUPER it likely reports unsupported, and f32 would waste the tensor cores anyway. Paths: (1) Slang-generated SPIR-V using VK_NV_cooperative_vector, passed through wgpu with the extension enabled at device creation; (2) wait for wgpu; (3) measure first whether a tiny MLP (2 to 3 layers, 16 to 32 wide) in plain compute already beats a procedural stack like the rock material. Order: 3, then 1. First candidate once that is solved: distill the geology rock material (one stack, a known cost, a 0.20 ms line it exceeds near the camera).

## Why it is a strong bet

- **Persistence comes from the state, not the network.** Video world models drift because the network is also the memory. In this engine the world is a pure function of (address, seed, measured data) (hard rule 3). Nothing needs to be remembered, so returning to a place shows the same place. A learned renderer here only answers "what does this look like", never "what was here".
- **Precedent.** Richter, AlHaija and Koltun, "Enhancing Photorealism Enhancement" (2021) translated GTA V G-buffers (depth, normals, albedo, material ids) into photo-like frames. Conditioning on real scene buffers made it far more stable than unconditioned generation.
- **We are already building the training data.** A state-to-pixels model needs pairs: a real photo plus the true state of the same place, from a known camera and time. The pose-matched references (vv014 Olympus, vv009 and vv001 for the valley mountains) are exactly those pairs.

## Critique (where it is weaker than it sounds)

1. **"All known states of the real world" overclaims.** Most state is inferred, not measured. Example from 2026-12-12: tree cover is measured per 38 m cell for only 30% of the Wasatch front, and the rest is a statistical prior. The honest claim: *measured where data exists, physically plausible where it does not, consistent everywhere.*
2. **Paired training data is the bottleneck.** Pose-matched photos with known state are rare, and most photos contain cities, other seasons and other weather. The masks we build for scoring (city, wires, foreground) are also the masks training needs.
3. **Persistent state does not mean persistent pixels.** A per-frame network invents detail that flickers and changes on revisit. Learned detail must be anchored to planet-fixed features (ADR 0009) and pass the pop gate (ADR 0010) and scale consistency (rule 4). The network should finish appearance, not create structure.
4. **Real time is tight.** Image-translation networks at 1080p cost tens of ms; our whole frame is 10 ms (Dive) or 41.7 ms (Valley View). The practical form is a **finishing pass**: the physical render gets geometry, light and haze right, and a small network adds the realism that is too expensive to compute, like DLSS but for appearance.

## Where the optimization could come from (hypotheses to measure)

Measured on the 4070 SUPER today (vv014, 1080p): clouds 7.99 ms, lighting.sun 2.04, grass 1.42, terrain 1.26, conifers 0.85, broadleaf 0.48, materials 0.46, geology 0.35. The win exists only if one network pass costs less than the shading it replaces at equal or better scores.

| Hypothesis | What the network replaces | How we test it |
|---|---|---|
| H1 | Cheap clouds (1/4 steps) plus network matches full clouds | Already spike `ai-0001` |
| H2 | Flat-ish materials plus network matches the full rock, soil and bark stacks | Offline: network on G-buffers rendered with micro-detail off, scored against the full render |
| H3 | Physical render plus network moves closer to the reference photos than any hand tuning | Offline: train on matched pairs, score held-out pairs with the vv014 and valley scorecards |

## Plan

1. **Collect pairs.** Every pose-matched reference (vv014, vv009, vv001, and later ones) also saves the engine's G-buffer and render at that pose. That costs nothing extra and builds the dataset.
2. **Offline spike (task ai-0004).** Train a small G-buffer to photo network on the pairs, evaluate on held-out photos. Gates:
   - it beats the plain render on the photo scores;
   - it is stable under a slow pan (temporal error) and invents no structure (edge and feature agreement with the G-buffer);
   - it costs ms that the frame can pay on the 4070 SUPER.
3. **ADR, only if the spike earns it.** It would amend rule 1 to allow model weights trained on photos, with stated limits: finishing only, deterministic inference, and a physical render that remains a complete fallback.

## How we would know this is wrong

- Held-out photo scores do not beat the plain render, or improve only on the training views.
- The network's cost on the 4070 SUPER is more than the shading it lets us drop.
- It flickers or invents features that the pop gate or scale-consistency checks catch, and training cannot fix it.

Related: [08-ai-and-hardware-acceleration-direction.md](08-ai-and-hardware-acceleration-direction.md) (direction 6 is this idea), [docs/goals/olympus-vv014.md](../goals/olympus-vv014.md).
