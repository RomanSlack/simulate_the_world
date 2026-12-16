# Spike S0+S3: first light and orbit-to-micrometre precision

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s0-first-light-and-precision.md](../../tasks/spikes/s0-first-light-and-precision.md).

## Run

```sh
cargo run --release            # headless, 1201 frames, writes ../../out/s0/
cargo run --release -- --video # also writes ../../out/s0/dive.mp4 (needs ffmpeg)
```

## What it does

- Sphere planet (R = 6,371 km) plus 11 nested grid levels centred on Twin Peaks, cell sizes 10 km down to 1 micrometre (factor 10 per level, each level 40x40 cells with the centre 4x4 replaced by the next finer level).
- Vertices stored relative to an anchor in f32; the CPU computes (anchor - camera) in f64 and sends it as an f32 offset. The view-projection has no translation. Reversed-Z infinite projection, near plane 5% of height above surface.
- Camera path: distance to target from 10^7 m to 10^-5 m, log-uniform, tilting from 85 to 30 degrees elevation.
- Per-frame GPU time from timestamp queries to `frames.jsonl`; a capture plus an analytic precision check every decade.

## Results (2026-12-10, RTX 4070 SUPER, driver 580.178.04, 1920x1080)

| Measure | Result |
|---|---|
| Worst screen error, anchor-relative f32 (all 13 decades) | 3.4e-4 to 6.0e-4 px |
| Worst screen error, naive absolute f32 | 0.6 px at 1 km, 8.5 px at 100 m, 1,050 px at 1 m, unusable below |
| Visual check | Grid lines crisp at every decade, no z-fighting between sphere and rings |
| GPU frame time (trivial scene, 330k verts) | p50 0.91 ms, p95 2.40 ms, p99 2.72 ms |

## Limits of this test (read before trusting it)

- Only one anchor, and the camera always looks at it. A real world has thousands of anchors and lateral flight; the per-anchor method generalizes, but this run did not exercise it.
- The precision check emulates the GPU's f32 math on the CPU; the GPU may use fused multiply-add, which differs slightly (only ever slightly better). The visual captures are the GPU-side confirmation.
- Synchronous readback every frame stalls CPU and GPU, so GPU clocks may be lower than in a pipelined renderer and the CPU time is meaningless. The p99 of 2.7 ms for a trivial scene says nothing about the real engine's budget.
- Sphere only: no ellipsoid, no terrain, no lighting.
