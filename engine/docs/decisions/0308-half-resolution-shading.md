# ADR 0308: One way to shade a smooth term at half resolution

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `render-core`, `lighting-gi`; any layer that later shades a term at half resolution

## Context

Full-screen terms each cost a share of the frame, and some of them carry little detail from pixel to pixel. Shading those on a quarter of the pixels saves most of their cost, but a careless upsample smears light across grass blades, crown edges and ridges, which is where the eye looks first. Layers should not each invent their own.

Measured on 2026-12-25 (RTX 4090 buffers of the live engine, 1920x1080, exposed as shown): one pixel of each 2 x 2 kept, brought back with bilinear x depth weights, error in 8-bit display levels of the final picture. "Over 3" is the share of pixels more than 3 levels off. `bench/halfres_dump.sh` makes the buffers, `bench/halfres/` reads them.

| Term | Pass cost | Error at half resolution | Verdict |
|---|---|---|---|
| Local light (`lighting.local`) | 0.37 to 0.59 ms (gi, RTX 4090 shared) | see below | the only candidate: visible at the feet, close to today's noise beyond |
| Haze (`atmosphere.composite`) | 0.08 to 0.10 ms, the whole pass (perf, L40S) | p99 at most 1.1 levels at 15 km visual range; over 3: at most 0.2% (CPU model of the transmittance) | safe, but at most a few hundredths of a ms to win (estimate) |
| Horizon sky visibility | part of `lighting.sun` | over 3: 11 to 24% of depth edges, 45 to 49% of pixels beside the sky | out |
| Sun, cloud and far shadow together (`light.sun_vis`) | 0.33 to 0.66 ms, `lighting.sun` | p99 9 to 75 levels at depth edges; over 3: 6 to 36% beside the sky | out |
| Material detail, 300 m and farther | 0.20 to 0.26 ms | albedo over 3: 1 to 61% of the ground, normals 4 to 41% (upper bound: shadow and grass on top are ignored) | out |
| Reflections (`lighting.reflect`) | 0.003 ms | not measured | nothing to win |

Local light, mean over 16 frames against the converged gather (64 frames, no filter), CPU twin of the shader, 480 x 270 windows. "Full" is today's pass, "half" the 4 x 4 upsample with the first weights (floor 1e-4 for both groups, which mix plants and ground beyond about 44 m at a 40 degree view; corrected since, table not run again):

| Window | Pixels | Full: mean / p99 / over 3 | Half: mean / p99 / over 3 |
|---|---|---|---|
| owner, grass at 5 to 10 m, cloud shade | depth edges | 0.43 / 3.6 / 1.7% | 0.52 / 4.1 / 2.3% |
| | inside blades | 0.61 / 3.9 / 2.5% | 0.68 / 4.8 / 3.6% |
| mid, tufts from 3 m | depth edges | 0.64 / 5.8 / 4.0% | 0.71 / 6.0 / 4.4% |
| owner, trees | depth edges | 0.35 / 3.2 / 1.2% | 0.43 / 3.6 / 1.8% |
| vv014, ridge | beside the sky | 0.17 / 1.5 / 0% | 0.18 / 1.8 / 0% |
| **owner-ground, grass at the feet** | depth edges | 2.35 / 10.6 / 28% | **3.47 / 17.7 / 41%** |
| | inside blades | 2.74 / 10.8 / 36% | **3.41 / 15.2 / 43%** |

Time of the pass at the owner pose, p50, RTX 4090, shared (indicative): 0.319 ms full, 0.146 ms half. Texture reads per pixel, counted in the shader: at most 89 full, about 33 half.

## Decision

1. A term shaded at half resolution writes `Rgba16Float` at half size: rgb the value, a the **key** of the full-size pixel it was shaded on. The key is the view distance in metres, negative for plants (leaves, blades, stems), 65504 for nothing.
2. The pixel shaded for each 2 x 2 changes every frame, in a cycle of four, so TAA sees every pixel shaded.
3. The upsample averages the half texels around a pixel, weighted by the key: the other group counts for almost nothing (1e-4). A sample of the same group more than 1 / 60 off in distance counts little (1e-2), not nothing: ground that recedes by more than that per row has rows without any sample at their own distance. One texture is read, not value and depth apart.
4. Code: `layers/render-core/shaders/halfres.slang` (`half_pick`, `half_key`, `half_weight`, `half_first`), CPU twin `stw_render_core::halfres`.
5. A term goes to half resolution only with an error table like the one above, split into ground, plants, depth edges and pixels beside the sky.

First user: `lighting.local`, behind `STW_LOCAL_HALF=1`, **off by default**: the error at the feet is large enough to see. Making it the default needs the full gather within a few metres of the eye and a picture comparison without clouds at a fixed exposure.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Depth-only weights | Grass and the soil under it stand at nearly the same distance |
| Fixed pixel of each 2 x 2 | Three of four pixels never shaded; thin blades missed for good |
| Half resolution for every term | See the table: most terms carry real detail, or cost too little to pay for the upsample |

## Consequences

- Blades one pixel wide keep an error of about half the difference to their neighbour, whatever the filter does (rev-fast-core, on a synthetic strip). The noise per frame grows by about half (0.034 to 0.051 of the factor at grass edges).
- Without TAA the cycle of four shows as flicker. Stills without TAA need the switch off.

## How we would know we were wrong

A blind review that finds halos at blades or crowns, or shimmer in a slow pan; or an exclusive timing in which the passes together save less than the table predicts.
