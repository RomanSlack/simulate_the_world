---
id: clouds-0037
layer: clouds
title: Apply the deck strength in the CPU density too
status: open
owner:
branch:
claimed_at:
depends: []
metric: clouds.determinism
---
`CloudParams::deck_fraction` thins or thickens the cloud deck during a storm. The GPU field applies it (`cl_column` in `shaders/cloud_field.slang` scales `cover_lod0`, `cover` and the water path of every layer). The CPU `cloud_density` takes the same `CloudParams` and ignores the field: `git grep deck_fraction` finds it only in the struct, `gpu.rs` and `apps/stw`. The stated CPU to GPU tolerance therefore holds only at 1. Found by reading at 6d5471657, not run.

**What a visitor sees:** `weather::air::rain_mm_h` decides rain at the eye with the CPU density. The storm's deck is about 0.72 to 0.90 while it rains (worked out by hand from `storm` in `weather/src/day.rs`), so the eye gets rain, and the ground gets wet, from a thicker cloud than the one drawn.

**Smallest fix:** in `cloud_density`, scale those three fields of the column by the same factor as the shader before `density_at`. For the regional front the factor is `lerp(1, deck_fraction, front weight)`, as in `cl_column`. `apps/stw` scales its own column by hand for the sunbeam; it does not go through `cloud_density`, so nothing is scaled twice.

`apps/stw` also calls `rain_mm_h` before it writes this frame's `deck_fraction`, so the value is one frame old. Harmless at normal speed, wrong for the first frame after a clock jump.

**Acceptance**
- `clouds_bench parity` with `deck_fraction` 0.5 (it needs an option for this) should fail the tolerance before and must pass after; unchanged at 1.
- Densities at 1 are bit-identical to before.
- With `--weather storm`, rain at the eye starts and stops with the shaft overhead in `layers/weather/tools/set.sh`.
