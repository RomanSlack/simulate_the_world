# Spike S2: Slang inside wgpu, wgpu vs raw Vulkan cost, experimental feature probe

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s2-stack-slang-vulkan.md](../../tasks/spikes/s2-stack-slang-vulkan.md).

## Rerun

```sh
./gen-shaders.sh            # slangc 2026.23.1 from /data/stw/tools/slang (writes shaders/gen/, committed)
export CARGO_TARGET_DIR=/data/stw/spikes/s2-target   # keep build output off the full / disk
cargo build --release
# Timings must go through the GPU lock (no concurrent benchmarks):
/home/roman/simulate_the_world/tools/gpu-lock $CARGO_TARGET_DIR/release/s2-stack all   # or: probe | rayquery | mesh | terrain | cpu
/data/stw/.venv/bin/python chart.py          # out/s2/s2_chart.png
```

Outputs land in `../../out/s2/` (gitignored): `probe.json`, `rayquery.json`, `mesh.json`, `terrain.json` (includes all raw GPU samples), `cpu.json`, and PNGs.

Slang: release v2026.23.1 (2026-12-03), `slang-2026.23.1-linux-x86_64.tar.gz`, unpacked to `/data/stw/tools/slang/2026.23.1/`. Source of the shaders under test: [shaders/terrain.slang](shaders/terrain.slang) and the hand-written baseline [shaders/terrain.wgsl](shaders/terrain.wgsl).

## Setup

RTX 4070 SUPER, NVIDIA 580.178.04, Vulkan backend, wgpu 31.0.1 (with the `spirv` cargo feature for `ShaderSource::SpirV`), rustc 1.92, i7-11700, Ubuntu 24.04. Release build, no Vulkan validation layers.

**GPU clocks.** An idle GPU drops to P5/P8 and inflates timings. Every timed terrain batch is one submission: 50 untimed dispatches, then 100 timed ones back to back; 3 rounds per path, path order rotated each round (300 timed dispatches per path). The CPU-overhead test submits about 2 ms of untimed "heater" work before each frame. A background thread sampled `nvidia-smi` every 100 ms during every timed section: always **P0, graphics clock 2640 to 2865 MHz (p50 2730)**. Clocks were not locked (needs root), so the GPU ran below its 3105 MHz maximum.

## Q1: experimental features on this driver

Every probe creates a fresh device with that one feature, adapter limits, and `ExperimentalFeatures::enabled()`.

| Feature | Adapter reports | Device creation | Exercised |
|---|---|---|---|
| EXPERIMENTAL_RAY_QUERY | yes | ok | **works**: 1-triangle BLAS + TLAS, 64x64 rays in a compute shader, 0 mismatches vs analytic test (126 edge rays excluded), hit t exact (error 0.0) |
| EXPERIMENTAL_RAY_HIT_VERTEX_RETURN | yes | ok | no |
| EXPERIMENTAL_RAY_TRACING_PIPELINES (+ _INDIRECT) | yes | ok | no |
| EXPERIMENTAL_RAY_TRACING_INVOCATION_REORDER (SER) | **no** | fails: `Unsupported features were requested: EXPERIMENTAL_RAY_TRACING_INVOCATION_REORDER` | n/a. wgpu wants `VK_EXT_ray_tracing_invocation_reorder`; driver 580 only exposes `VK_NV_ray_tracing_invocation_reorder` |
| EXPERIMENTAL_MESH_SHADER (+ _MULTIVIEW, _POINTS) | yes | ok | **works**: mesh shader (no task shader) emits one meshlet with one triangle into a 256x256 target; 20,808 lit pixels vs 20,972 expected (0.8%, edge rasterization) |
| EXPERIMENTAL_COOPERATIVE_MATRIX | yes | ok | no. Docs say "8x8 f32 only"; on this driver wgpu actually exposes 16x16x16, 16x8x16, 16x8x8 with f16 inputs and f16 or f32 accumulators (`Adapter::cooperative_matrix_properties`). The doc comment is stale |
| PASSTHROUGH_SHADERS | yes | ok | yes (Q2 path c) |
| SHADER_INT64, SHADER_INT64_ATOMIC_ALL_OPS, SHADER_FLOAT32_ATOMIC, SHADER_F64, SHADER_F16, SUBGROUP | yes | ok | no |
| TIMESTAMP_QUERY_INSIDE_PASSES, MULTI_DRAW_INDIRECT_COUNT, BUFFER_BINDING_ARRAY, PARTIALLY_BOUND_BINDING_ARRAY, IMMEDIATES, MULTIVIEW | yes | ok | no |

A single device with all 73 reported features also creates fine. Both exercised shaders are WGSL through naga (`enable wgpu_ray_query;`, `enable wgpu_mesh_shader;`). Images: `out/s2/rayquery_hits.png`, `out/s2/mesh_triangle.png`.

## Q2: one Slang kernel, eight ways into wgpu

Kernel: 8-octave gradient-noise fBm on a 4096 x 4096 grid, writing 64 MB of f32 heights. All randomness is an integer hash of integer lattice coordinates (lattice period 1024 samples down to 8, world origin (-1234567, 7654321), seed 20261210), so the only float math is gradient dot products and quintic interpolation. Output range -1093 m to +869 m.

| Path | Compiles + runs | Output vs (d) | GPU ms p50 | GPU ms p95 |
|---|---|---|---|---|
| (a) Slang -> WGSL -> naga | yes | bit-identical | 0.977 | 1.17 |
| (b) Slang -> SPIR-V -> naga spv-in (`ShaderSource::SpirV`) | yes | bit-identical | 0.981 | 1.19 |
| (c) Slang -> SPIR-V passthrough (no naga) | yes | bit-identical | **0.797** | 1.01 |
| (d) hand WGSL -> naga (baseline) | yes | (baseline) | 0.972 | 1.17 |
| (e) hand WGSL -> naga, all runtime checks off | yes | bit-identical | 0.806 | 1.01 |
| (f) hand WGSL -> naga, only bounds checks off | yes | bit-identical | 0.968 | 1.18 |
| (g) hand WGSL -> naga, only loop bounding off | yes | bit-identical | 0.795 | 1.00 |
| (h) Slang -> SPIR-V -> naga, only loop bounding off | yes | bit-identical | **0.802** | 1.01 |

- All eight outputs have the same FNV-64 checksum (`26a221d2dec87245`). No naga or Slang warnings.
- Versus a single-threaded Rust f32 reference on the CPU (no FMA): max abs difference 0.37 mm, mean 0.03 mm, 26% of samples bit-exact. The GPU contracts multiply-adds into FMA. So "same inputs, same terrain" holds across our shader paths on one GPU, but bit-exact CPU/GPU agreement does not come for free. Rule 3 (determinism) needs a stated tolerance or an integer-only generator where it matters.
- **The 0.17 ms (18%) gap between naga and passthrough is entirely naga's `force_loop_bounding`** (an injected loop counter that guards against UB from infinite loops). Bounds checks cost nothing measurable here (f vs d). With loop bounding off, naga-compiled code is as fast as raw SPIR-V (g, h vs c). It is switched off per module with the `unsafe` `Device::create_shader_module_trusted(desc, ShaderRuntimeChecks { force_loop_bounding: false, .. })`.
- Slang's WGSL output is clean and naga accepts it without changes. Slang's SPIR-V (default options plus `-O2`) goes through naga's SPIR-V frontend without changes too.
- Module + pipeline creation took 1 to 110 ms per path. That number is dominated by the NVIDIA driver's shader cache (hits come back in about 1 ms), so it is not a comparison between paths.

Spread: each path has a tight floor (p5 to p50 within 2%) plus occasional slow samples up to 1.2 to 1.5 ms. Those happen in every path, which points to the shared desktop GPU (monitors attached), not to the shader. Compare p50s.

## Q3: does wgpu cost GPU time compared with raw Vulkan, and is an ash comparison needed?

**The argument, examined.** "Path (c) is the same SPIR-V as raw Vulkan, so (c) is raw Vulkan's GPU time" holds for **what happens inside a dispatch**. wgpu hands the driver the identical SPIR-V, the driver compiles it the same way, and the kernel runs the same. A raw-Vulkan run of this dispatch would re-measure (c). That is a tautology, so it is not worth writing ash for.

The argument does **not** cover what wgpu does **between** dispatches, or what it cannot do at all:

1. **Barrier policy (measured).** wgpu tracks usage per dispatch. A read-write storage buffer is an "unordered" use on Vulkan (`wgpu-hal` `get_ordered_buffer_usages`), so every dispatch in a compute pass that reuses the same read-write buffer gets a pipeline barrier, even when the writes are disjoint. Measured below: 2,000 tiny dispatches cost **4.7 ms of GPU time with per-dispatch barriers vs 0.20 ms without**. Raw Vulkan could skip barriers for writes it knows are disjoint. Inside wgpu the same 0.20 ms comes from giving each dispatch its own buffer (F) or its own pass (D), and an indirect GPU-driven design (one large dispatch, E) avoids the issue entirely.
2. **CPU overhead (measured for wgpu only).** See the table below. Raw Vulkan was not measured.
3. **No second queue / async compute (structural, not measurable yet).** That only matters once a real frame has independent compute (atmosphere LUTs, terrain generation) to overlap with raster. Without a frame graph there is nothing honest to time.
4. **Driver features wgpu does not expose.** The driver offers `VK_EXT_descriptor_buffer`, `VK_EXT_device_generated_commands`, `VK_EXT_shader_object`, `VK_NV_cooperative_matrix2`, and SER (NV only). wgpu 31 exposes none of these.

**Conclusion: no ash comparison now, on purpose.** For kernel code quality it would re-measure (c). For items 1 to 4 the answer depends on the engine's real frame (pass structure, queue overlap, which extensions we would use), which does not exist yet. A synthetic ash frame would measure a frame we will not build. What would change this: a Phase 1 pass that misses its budget because of barriers, the single queue, or a missing extension. Then the fix is `wgpu-hal`/raw Vulkan **for that pass**, as ADR 0001 already allows.

### 2,000 small dispatches in one frame (wgpu CPU encode + submit, and GPU time)

Each dispatch is 1 workgroup of 64 threads (64 hash iterations, one u32 store). 200 frames after 30 warmup frames; the GPU stayed in P0 at about 2.86 GHz. CPU time runs from `create_command_encoder` through `queue.submit` returning and excludes waiting for the GPU.

| Scenario | CPU p50 ms | CPU p95 ms | GPU p50 ms |
|---|---|---|---|
| (A) 1 pass, bind once, 2000 dispatches, same output buffer | 4.05 | 10.7 | 4.68 |
| (B) 1 pass, rebind (dynamic offset) per dispatch, same buffer | 5.73 | 11.9 | 4.74 |
| (C) 1 pass, switch pipeline + rebind per dispatch, same buffer | 5.67 | 11.1 | 4.82 |
| (F) 1 pass, own bind group + own output buffer per dispatch | 3.79 | 10.0 | 0.20 |
| (D) 2000 passes, 1 dispatch each, same buffer | 0.95 | 2.1 | 0.20 |
| (E) reference: 1 dispatch of 2000 workgroups | 0.07 | 0.15 | 0.011 |

- **Absolute CPU bound: 2,000 dispatches cost wgpu 1 to 6 ms of CPU (0.5 to 2.9 us each), p95 up to 12 ms.** That is a large share of a 10 ms frame, so many small dispatches or draws per frame are not viable on wgpu. The GPU-driven plan (few indirect dispatches and draws) is a requirement, not just an optimization. E shows the same work costs 0.07 ms CPU when expressed as one dispatch.
- Most of the CPU time is in `CommandEncoder::finish` (A: 3.6 of 4.05 ms), where wgpu-core does resource tracking and records barriers.
- Unexpected: one pass per dispatch (D) is about 4x cheaper on the CPU and over 20x cheaper on the GPU than one pass with 2,000 dispatches on the same buffer (A). wgpu-core still records a barrier at every pass boundary (`insert_barriers_from_tracker`). A read-modify-write chain test (every dispatch increments the same 64 counters) ends with exactly 2000 in every counter for both shapes, across 5 trials, so ordering is correct in both. Why the inter-pass barrier is so much cheaper on this driver is **not determined**; no Vulkan API-dump layer is installed to inspect the command stream. A wall-clock check (submit to readback) agrees with the timestamps, so this is not a timestamp artifact.

## Limits of this test (read before trusting it)

- One kernel. It is ALU- and hash-heavy with one 64 MB store. Kernels with complex control flow, shared memory, subgroup ops, or texture sampling could show a different naga gap, in either direction.
- Ray query and mesh shaders got smoke tests only: one triangle, one meshlet, WGSL only. Not tested: large BLAS/TLAS builds and refits, task shaders, many meshlets, performance, and running under validation layers. Slang -> SPIR-V for ray query or mesh shaders through naga's SPIR-V frontend is **untested**, and Slang's WGSL target does not support them at all.
- Cooperative matrix was probed, not exercised.
- Clocks were not locked; P0 at 2.6 to 2.9 GHz. The display shares the GPU, which shows up as p95 outliers.
- CPU numbers come from one machine with a release build. Raw Vulkan CPU cost was **not measured**. The common expectation that it is sub-microsecond per dispatch is UNVERIFIED here.
- Passthrough has no naga validation or reflection: wrong bindings are not caught by wgpu, and explicit bind group layouts are required. This spike only exercised the correct case.
- Slang was driven through the `slangc` CLI. The Slang reflection API and Rust bindings were not evaluated.

## Verdict for ADR 0001

1. **Shader language: Slang.** It compiles to WGSL and to SPIR-V that both wgpu paths accept unmodified, gives bit-identical results to hand-written WGSL, and runs exactly as fast. Recommended pipeline: **Slang -> SPIR-V -> naga (`ShaderSource::SpirV`)**. That keeps naga validation and reflection (`layout: None` works), and with `force_loop_bounding` off for trusted engine shaders it matches passthrough speed (0.802 vs 0.797 ms). Keep loop bounding on in debug builds. Use `PASSTHROUGH_SHADERS` only for SPIR-V that naga's frontend cannot parse (to be found out per feature: RT, mesh, cooperative matrix). Keep WGSL/WESL as the fallback, plus a "web tier" target via Slang's WGSL output.
2. **Raw Vulkan path: not needed soon.** There is no GPU-side kernel penalty. wgpu's real costs are per-dispatch CPU overhead (0.5 to 2.9 us) and over-synchronization of same-buffer dispatches (about 2.3 us GPU each). Both disappear with the GPU-driven, few-large-dispatch design we already planned. Revisit per pass, through the existing `wgpu-hal` escape hatch, when async compute or an unexposed extension (device-generated commands, descriptor buffers, SER) is needed for a measured budget miss.
3. **Experimental features we can rely on:** ray query and mesh shaders **work on this driver** in a smoke test, so they are usable for optional, flag-gated paths now. They are not yet a dependency for M2 (as ADR 0001 already says) until a heavier test passes (big TLAS, many meshlets, validation layers). RT pipelines and cooperative matrix (f16 16x16 available) create devices but are unexercised. SER is unavailable on driver 580 through wgpu.
