# Spike S1: runtime-generated terrain clusters

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s1-live-cluster-geometry.md](../../tasks/spikes/s1-live-cluster-geometry.md).

## Run

```sh
cargo build --release
../../tools/gpu-lock ./target/release/s1-live-geometry --target-px 4 --tag px4   # writes ../../out/s1/px4/
./target/release/s1-live-geometry --target-px 4 --video --tag px4-video           # plus flight.mp4
```

## What it does

- Flat 131 km x 131 km procedural terrain (no planet curvature, no real data). Quadtree to level 20 (1.56 cm cells). Each node is a cluster of 8x8 quads (81 vertices, 128 triangles).
- **Generation on the GPU from the integer address alone:** vertex positions are integers in "finest units" (1/64 m); each noise octave's lattice is an exact bit shift of those integers, so there is no float precision loss at any depth. Each node sums only the octaves its grid can represent (wavelength at least 2 cells): the generator *is* the level-of-detail system, no mesh simplification needed.
- CPU selects leaves by screen-space error (cell projected size above the target in pixels splits), frustum-culls, manages a 131,072-slot GPU pool with LRU eviction, and sends new nodes as compute jobs.
- Rendering: one instanced draw with vertex pulling from the pool; per-node f32 offset (anchor - camera) as in S0.
- Camera: descends from 30 km to 100 m, flies 5 s at 447 m/s (1000 mph) 100 m above ground, slows and lands at 2 m. 1,100 frames at a simulated 100 FPS.
- The render pass is repeated 6 times per frame to keep GPU clocks up; timings use the warm repeats.

## Results (2026-12-10, RTX 4070 SUPER, 1920x1080, final run under `tools/gpu-lock`)

4 px target (cells about 4 px on screen):

| Segment | New clusters/frame p50 / p99 | Generate GPU ms p50 / p99 | Draw GPU ms p50 / p99 | Triangles p50 |
|---|---|---|---|---|
| Descent 30 km to 100 m | 130 / 297 | 0.009 / 0.013 | 0.14 / 0.27 | 1.1 M |
| **Stress: 447 m/s at 100 m** | **192 / 259** | **0.035 / 0.041** | **1.04 / 1.19** | 2.8 M |
| Landing to 2 m | 107 / 282 | 0.040 / 0.054 | 1.48 / 1.91 | 3.6 M |

2 px target (4x the triangles; earlier run, not under the lock): stress 745 new clusters/frame p50, generation 0.09 ms, drawing 4.4 ms p50 / 8.4 ms p95 for 10.4 M triangles; landing 13.7 M triangles, 5.1 ms.

CPU selection (naive, single-threaded, full traversal every frame): 5 ms during descent, 10 to 14 ms p50 and up to 60 ms in stress and landing. **Unreliable as absolute numbers**: the machine was under heavy unrelated load (load average about 46 on 16 threads) during all runs. The scaling (cost grows with visited nodes) is what matters.

> **Correction (from spike S1b, same day):** even the "final run under the lock" below was taken with the GPU mostly at 660 MHz instead of 2,835 MHz (the repeat trick was not enough to wake it). S1b re-measured with the GPU verified at full clock in 274 of 278 power-state samples: drawing 2 px terrain (10 to 14 M triangles) costs about 0.9 to 1.3 ms with hardware rasterization, not 4 to 8 ms. Treat the draw timings in this file as roughly 4x too high. See [../s1b-gpu-selection/README.md](../s1b-gpu-selection/README.md).

## Verdict

- **The feared risk is retired for heightfield terrain.** Generating clusters live costs about 0.04 ms per frame at the stress case, 1 to 3% of the 1.5 ms generation budget. Nanite's offline simplification step is not needed when the generator produces each level of detail directly.
- **New bottleneck: selection and residency on the CPU.** A full per-frame tree walk in single-threaded Rust costs 5 to 14+ ms. It must move to the GPU (persistent-thread or level-by-level compute traversal, as Nanite does for culling) or become incremental. This is well-trodden ground, not a research risk.
- **Triangle size matters.** At 4 px cells, hardware rasterization of 3 to 4 M triangles costs about 1 to 1.5 ms. At 2 px it costs 4 to 8 ms. Pixel-sized detail everywhere will need a compute (software) rasterizer for tiny triangles, as Nanite uses. That becomes spike S1b.
- **Benchmark lesson:** an idle GPU drops to a low power state (P5/P8); the first runs measured 2.8 to 7.7 ms for drawing that really costs 0.8 to 1.5 ms. The bench must keep the GPU busy and record the power state.

## Limits of this test (read before trusting it)

- Heightfield terrain only. Trees, grass, rocks with overhangs, and anything non-heightfield are not tested; their generators must also produce LOD directly (fewer, wider blades; pruned branches; impostors), and that is unproven here.
- No crack handling between neighbouring levels (no skirts, no geomorphing) and no popping control. Visible at close range in motion.
- No planet curvature, no real elevation data, no lighting worth the name.
- Generation is cheap partly because the content is cheap (up to 23 octaves of gradient noise). Real generators (erosion-aware terrain, ecology-driven placement) will cost more per cluster.
- Selection, frustum culling, and residency on the CPU with a naive LRU (eviction spikes up to hundreds of ms in an earlier run).
