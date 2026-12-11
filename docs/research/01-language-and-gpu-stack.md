# 01: Language, GPU API, and Shader Stack

Status: research note, 2026-12-10. Reference machine: Linux, RTX 4070 SUPER 12 GB (driver 580.178.04 observed locally), rustc 1.92.0 installed.

Anything I could not confirm from a primary or near-primary source is marked **UNVERIFIED**.

---

## TL;DR recommendation

1. **Language: Rust.** **GPU API: wgpu (pin v31.0.x, released 2026-12-04)**, with a planned escape hatch to `wgpu-hal` / raw Vulkan (`as_hal`, `texture_from_raw`) for the few passes where wgpu falls short. Do **not** start on raw Vulkan (ash) or C++.
2. **Shaders: WGSL as the source of truth, written as WESL** (WGSL plus imports and `@if` conditional compilation; Bevy 0.20 adopted it in Oct 2026). naga validates every shader at load time and can emit SPIR-V, so the same source also feeds a future native-Vulkan path. Allow **Slang -> SPIR-V via `PASSTHROUGH_SHADERS`** only as a native-only lane for things naga cannot express yet. Do not use rust-gpu as the primary shading language.
3. **Bevy: don't use it as the base engine.** Read it for reference, and possibly borrow individual crates (for example `bevy_ecs`) after a separate evaluation. Our needs (an f64 planet frame, orbit-to-microscope LOD, our own render graph, layers owned by agents) don't fit its f32 `Transform` world and its 3-4 month cycle of breaking releases.
4. **Treat web as a reduced-fidelity secondary target, not a parity target.** Browser WebGPU has no mesh shaders, ray tracing, bindless, 64-bit atomics, f64 or multi-draw-indirect-count, and Linux browser coverage is still partial. Keep the core crates wasm-compatible where it costs little, and design a "web tier" later.
5. **Precision:** f64 on the CPU for all world state. Upload camera-relative f32 to the GPU. Use reversed-Z with a `Depth32Float` infinite far plane (no logarithmic depth). Use nested local frames for the micro and microscope scales. **Never rely on GPU f64**: it runs at 1/64 rate on Ada, doesn't exist on the web, and wgpu only offers it as a native-Vulkan SPIR-V feature.
6. **Benchmark harness:** headless (surfaceless) wgpu rendering to a texture, with GPU time from `TIMESTAMP_QUERY` via `wgpu-profiler` and CPU time from Tracy. Run perf on a self-hosted runner on the 4070 SUPER with locked clocks. Generate golden images on lavapipe for cross-machine reproducibility.

Confidence: **high** on Rust + wgpu + WGSL for the next 12 months. **Medium** that we'll never need a raw-Vulkan rewrite: wgpu's ray tracing is still experimental and Vulkan-only, and it has a single queue (no async compute).

---

## 1. Language + API comparison

Scores: 1 (poor) to 5 (best), for this project specifically.

| Criterion | Rust + wgpu | Rust + ash (raw Vulkan) | C++ + Vulkan | Zig / Odin + Vulkan or wgpu-native | Bevy as base |
|---|---|---|---|---|---|
| Perf ceiling on 4070S | 4: GPU-side is near native. CPU overhead from validation and tracking. One queue, no async compute | 5 | 5 | 5 (raw Vulkan) | 3-4: wgpu ceiling plus engine overhead and opinions |
| Agent mistakes caught at compile time | 5: borrow checker, `Send`/`Sync`, safe API. Runtime validation gives readable errors | 3: Rust helps on the CPU side, but almost every Vulkan call is `unsafe` and sync bugs are silent without validation layers | 2: UB, lifetime and sync bugs compile cleanly | 2-3: Zig is pre-1.0 (0.16.0, 2026-04-14) and churns. Odin is niche | 4 (it's Rust, but ECS scheduling bugs are runtime) |
| Agent fluency (training data) | 4: lots of wgpu/WGSL examples, though the API changes every major release | 3 | 5: most graphics literature and samples | 1-2 | 3: API churn each release confuses models |
| Debuggability by agents | 4: deterministic validation errors, naga shader errors, RenderDoc works on the Vulkan backend | 3 | 4: best tool support (Nsight etc.) | 2 | 3 |
| Cross-platform | 5: Vulkan, DX12, Metal, GL, WebGPU | 3: Linux and Windows. macOS needs MoltenVK | 3 (same as ash) | 3 | 5 |
| Browser | 4: same code compiles to wasm and WebGPU (feature-limited) | 1 | 2 (Emscripten plus Dawn, a different API) | 2 | 4 |
| VR (OpenXR) | 3: possible via hal interop, no first-class support | 5 | 5 | 4 | 3 (`bevy_oxr`, community) |
| Mesh shaders / HW ray tracing today | 3: experimental flags, see section 2 | 5 | 5 | 5 | 3 (inherits wgpu) |
| Parallel-agent friendliness (crate isolation, cargo workspaces) | 5 | 4 | 2 (build systems, headers) | 3 | 3 (one big dependency) |

Notes:
- **Why not ash first:** `ash` on crates.io is still `0.38.0+1.3.281` (Vulkan 1.3 bindings). Vulkan 1.4.341 bindings exist only in forks such as `jay-ash 0.2.0+1.4.341`. So the newest features, like `VK_EXT_descriptor_heap` (shipped Jan/Feb 2026, needs NVIDIA driver 610+), would need a fork or generated bindings anyway. Our local driver is 580, so descriptor heaps aren't even available yet.
- **Why not C++:** it has the highest ceiling and the best literature. But with swarms of agents, memory-safety and threading mistakes would turn into heisenbugs instead of compile errors. That is the main reason to choose Rust.
- **Counter-evidence for Rust:** Rust-SWE-bench (ICSE '26, arXiv 2602.22764) found the best agent framework resolved only 21.2% of real Rust repository issues, with strict type and trait rules a major cause. arXiv 2608.00661 found type-mismatch errors are a much larger share of LLM errors in Rust (43.4%) than in C++ (20.3%). I read these as "Rust makes agents fail loudly", which is what we want for hill climbing, but they also mean slower agent throughput. **UNVERIFIED:** I found no head-to-head 2026 study of agent success on Rust vs C++ graphics code.
- **Bevy status:** 0.19 shipped June 2026, 0.20 shipped 2026-10-08 (Solari path tracer now on Metal, WESL shaders, a `draw_mesh_tasks` mesh-shader API that is "not supported on web platforms").

---

## 2. wgpu feature status (v31.0.1, 2026-12-05)

Release cadence in 2026: v29.0.0 (2026-03-19), v30.0.0 (2026-07-01), v31.0.0 (2026-12-04), v31.0.1 (2026-12-05). Expect breaking API changes roughly every quarter.

| Capability | wgpu feature flag(s) | Status | Backends | Web? | Source |
|---|---|---|---|---|---|
| Mesh + task shaders | `EXPERIMENTAL_MESH_SHADER` (+ `_MULTIVIEW`, `_POINTS`) | Experimental | Vulkan, DX12, Metal (v28 Dec 2025: Vulkan. v30: Metal full plus naga HLSL out. v31: validation fixes) | No | [Features docs][feat], [CHANGELOG][cl] |
| Ray query (inline RT) + acceleration structures | `EXPERIMENTAL_RAY_QUERY`, `ACCELERATION_STRUCTURE_BINDING_ARRAY`, `EXPERIMENTAL_RAY_HIT_VERTEX_RETURN` | Experimental | Docs list **Vulkan only** for ray query. Procedural AABB BLAS since v30. TLAS binding arrays since v29 | No | [feat], [releases][rel] |
| Ray tracing pipelines (raygen/hit/miss, SBT) | `EXPERIMENTAL_RAY_TRACING_PIPELINES`, `_INDIRECT`, `EXPERIMENTAL_RAY_TRACING_INVOCATION_REORDER` (SER) | **New in v31.0.0**, experimental | Vulkan (indirect and SER are Vulkan-only) | No | [cl] |
| Bindless / descriptor indexing | `TEXTURE_BINDING_ARRAY`, `BUFFER_BINDING_ARRAY`, `STORAGE_RESOURCE_BINDING_ARRAY`, `SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING`, `PARTIALLY_BOUND_BINDING_ARRAY` | Stable (native-only) | Vulkan, DX12, Metal (buffer arrays on Metal since v30) | No | [feat] |
| 64-bit integers / atomics | `SHADER_INT64`, `SHADER_INT64_ATOMIC_MIN_MAX`, `SHADER_INT64_ATOMIC_ALL_OPS`, `TEXTURE_INT64_ATOMIC` | Stable (native-only) | Vulkan, DX12 SM6.6+, Metal (min/max; texture atomics on Apple8+ since v31) | No | [feat] |
| f32 atomics | `SHADER_FLOAT32_ATOMIC` | Stable (native-only) | Vulkan, Metal | No | [feat] |
| Subgroups | `SUBGROUP`, `SUBGROUP_VERTEX`, `SUBGROUP_BARRIER`, `COMPUTE_PIPELINE_SUBGROUP_SIZE` (Metal, v31) | Stable | Vulkan, DX12, Metal. `SUBGROUP` also on WebGPU | Yes (compute + fragment) | [feat], [cl] |
| Timestamp queries | `TIMESTAMP_QUERY`, `TIMESTAMP_QUERY_INSIDE_ENCODERS`, `TIMESTAMP_QUERY_INSIDE_PASSES` | Stable. v31 fixed a Vulkan near-zero-duration bug | All native. Inside-pass is not on Apple GPUs | Pass-level only | [feat], [cl] |
| f16 | `SHADER_F16` (`SHADER_I16` for i16/u16 since v30) | Stable | Vulkan, Metal, DX12, WebGPU | Yes | [feat] |
| f64 | `SHADER_F64` | Stable but "often much slower" | Vulkan only, "in SPIR-V shaders". **UNVERIFIED** whether naga WGSL accepts `f64` end to end | No | [feat] |
| Multi-draw indirect (+count) | `multi_draw_indirect*` (core on native), `MULTI_DRAW_INDIRECT_COUNT` | Stable | Count variant: DX12, Vulkan 1.2+. Metal emulates fixed-count via ICBs (v31) | No (count) | [feat], [cl] |
| Multiview (VR stereo) | `MULTIVIEW`, `EXPERIMENTAL_MESH_SHADER_MULTIVIEW` | Stable / experimental | Vulkan, Metal, DX12 | No | [feat] |
| Push constants | `IMMEDIATES` (`var<immediate>`, replaced `PUSH_CONSTANTS`) | Stable native, web proposal | All native | Proposal | [feat] |
| Cooperative matrix | `EXPERIMENTAL_COOPERATIVE_MATRIX` (8x8 f32 only) | Experimental | Metal, Vulkan | No | [feat] |
| Raw shader passthrough | `PASSTHROUGH_SHADERS` (unsafe, optional reflection) | Stable | Vulkan (SPIR-V), DX12, Metal, WebGPU | Yes | [feat] |
| Multiple queues / async compute | n/a | **Missing**: one queue per device | n/a | n/a | [wgpu#5525][mq] |
| Native interop (escape hatch) | `as_hal`, hal `texture_from_raw`, `Instance::from_raw`, Vulkan semaphore and DMA-BUF helpers (v30/v31) | Stable, unsafe | Vulkan, DX12, Metal | n/a | [cl], [moz2002395] |

Takeaways for us:
- Everything we need for GPU-driven terrain, vegetation and grass rendering is available on the 4070S: bindless arrays, 64-bit atomics (visibility-buffer / software-raster tricks), subgroups, multi-draw-indirect-count, and mesh shaders (experimental but on all three native backends).
- Hardware RT is usable for ray query on Vulkan. Full RT pipelines are only days old in v31 (2026-12-04), so budget for bugs.
- The biggest structural gap is **no async compute queue**. Atmosphere LUTs, terrain streaming and simulation compute would serialize with graphics. Mitigation is in section 7.

---

## 3. Shader language

| Option | Feeds wgpu | Feeds future raw Vulkan | Web | Mesh/RT/subgroup on wgpu | Agent fluency | Verdict |
|---|---|---|---|---|---|---|
| **WGSL / WESL (naga)** | Native path, full validation, wgpu extensions for mesh/RT/bindless | naga emits SPIR-V (`naga` CLI or library) | Yes, but must stay within core plus browser features | Yes (via naga extensions such as `enable wgpu_binding_array;`) | Good, growing | **Primary** |
| **Slang** (latest v2026.23.1, 2026-12-03) | Via SPIR-V with `PASSTHROUGH_SHADERS` (no naga validation), or via Slang's WGSL output | Best: first-class SPIR-V, used in Vulkan samples, NVIDIA backing, Khronos-hosted | Via WGSL target, but that target does **not** support ray tracing, mesh shaders, wave intrinsics, or non-32-bit atomics | Only through SPIR-V passthrough | Medium (HLSL-like, which helps) | **Native-only lane** for advanced passes, optionally later |
| **HLSL -> SPIR-V (DXC)** | Passthrough only | Yes | No | Passthrough | Highest (lots of samples) | Superseded by Slang for our purposes |
| **rust-gpu** (v0.11.0, Oct 2026, pinned `nightly-2026-08-15`) | SPIR-V, passthrough or naga | Yes | Not directly | Partial | Low | No: nightly pin, small ecosystem, frequent breaks |

Rationale:
- WGSL is the only language that goes through **naga validation on every backend, including the browser**. That gives agents a precise error message instead of a driver crash, which matters more for hill climbing than language ergonomics.
- WESL adds the module system WGSL lacks. The `wesl` crate (0.4.x) is pre-1.0 (edition `2026_pre`), but Bevy 0.20 adopting it makes it the de facto Rust-ecosystem standard. **UNVERIFIED:** whether WESL imports are fully spec-complete as of Dec 2026.
- Slang's language (generics, interfaces, modules, autodiff) is better, but on wgpu it means unvalidated passthrough and reflection we would have to own. Keep the door open: write in "portable WGSL style" (no WGSL-only quirks in hot kernels) so a later port is mechanical.
- **No official Slang integration in wgpu** appears in the v29-v31 changelogs. Slang would be invoked from `build.rs` (`slangc -target spirv`). **UNVERIFIED:** maturity of Rust bindings to the Slang API.

---

## 4. Browser WebGPU (late 2026)

| Browser | Windows | macOS | Linux | Android / iOS | Source |
|---|---|---|---|---|---|
| Chrome / Edge (Dawn) | Stable since 113 | Stable since 113 | Stable on Intel Gen12+ since 144 (Jan 2026). NVIDIA on Wayland (driver 535.183+) since 147. Other GPUs need a flag | Android 12+ stable since 121 | [impl-status] (edited 2026-10-02), [chrome-147] |
| Firefox (wgpu) | Stable since 141 | Apple Silicon since 145 (macOS 26), all macOS since 147. Intel Macs: Nightly | **Nightly only**. Mozilla "expects" a 2026 Linux release. **UNVERIFIED** whether it shipped Oct-Dec 2026 | Android behind a flag | [impl-status] |
| Safari | n/a | Default-on since Safari 26 | n/a | iOS/iPadOS/visionOS 26 | [impl-status], [webdev] |

Feature progress in Chrome 2026: `subgroup_id` (144), subgroup uniformity (145), subgroup size control (151-152, Aug 2026). Spec status: WGSL Candidate Recommendation drafts dated Jan 2026.

Is a web build realistic? **Yes, as a reduced tier.** Browser WebGPU lacks mesh shaders, RT, binding arrays, 64-bit atomics, f64 and draw-count indirect, and imposes tighter limits and no multithreaded encoding. A web build would need separate fallback paths (compute-driven culling into plain indirect draws, no RT, smaller streaming budgets). Hitting 100 FPS with photoreal grass in a browser on typical hardware is not credible. A "fly-through at medium quality" demo is. Recommendation: CI-check that core math, terrain data and sim crates compile to `wasm32`, and defer the renderer's web tier.

---

## 5. Headless benchmarking, CI and profiling

**Headless rendering.** wgpu doesn't need a surface: request an adapter with `compatible_surface: None`, render to a `Texture`, copy to a `MAP_READ` buffer, write a PNG. On NVIDIA's proprietary Linux driver, Vulkan compute and offscreen graphics work without X or Wayland. **UNVERIFIED** on this exact box (needs a smoke test).

**Determinism.**
- The same GPU, driver, binary and inputs normally give bit-identical images. Across vendors and drivers they do not.
- Plan:
  - Fixed-timestep simulation with seeded RNG.
  - A scripted camera path ("orbit -> valley -> grass -> cell") as a replayable file.
  - Perceptual image diff (for example FLIP or SSIM thresholds) on the real GPU.
  - Exact diffs only on lavapipe.
- wgpu's own CI uses lavapipe (Linux Vulkan), llvmpipe (GL) and WARP (DX12) ([wgpu README][wgpu-ci]). lavapipe lacks mesh shaders and RT. **UNVERIFIED** for current Mesa, so RT and mesh paths must be tested on real hardware.

**Perf CI.**
- GitHub-hosted standard runners have no GPU, so register the 4070 SUPER box as a **self-hosted runner** for frame-time benchmarks.
- Stabilize the numbers:
  - `nvidia-smi --lock-gpu-clocks` (needs root).
  - Fixed resolution, `PresentMode::Immediate` or headless.
  - Warm-up frames, then report median and p99 GPU ms per pass.
- Store results as JSONL per commit so agents can hill-climb against a history.

**Profiling stack.**

| Tool | Version seen | Fit with wgpu | Notes | Source |
|---|---|---|---|---|
| `wgpu-profiler` | 0.27.0 | Native: scoped timestamp queries, Chrome-trace JSON, `tracy` and `puffin` features | Version tracks wgpu majors. **UNVERIFIED** whether a wgpu-31-compatible release exists yet | [wgpu-profiler] |
| Tracy | n/a | CPU zones via `tracy-client` / `profiling` crate, GPU zones via wgpu-profiler | Best combined CPU+GPU timeline | [wgpu-profiler] |
| puffin | n/a | Same, lighter, in-app UI | Good for agent-readable dumps | [wgpu-profiler] |
| RenderDoc | 1.40 (2025-09) to 1.43 | Works with wgpu's Vulkan backend. Has a Python API for scripted capture | Latest 2026 version **UNVERIFIED** | [renderdoc] |
| Nsight Graphics | 2026.4 | Vulkan capture, GPU Trace, RT Inspector, shader profiler on Linux | **2026.4 adds an MCP server so AI agents can capture and analyze GPU traces, but it is Windows-only (alpha), with Linux "planned"**. `ngfx-capture` CLI for automation. Pipeline libraries and shader objects not supported in capture | [nsight-2026.4] |
| Nsight Systems | 2026.2.x | System-level CPU/GPU timeline | | [nsys] |

---

## 6. Precision: orbit to microscope

| Topic | Decision | Why |
|---|---|---|
| World coordinates | `f64` (`glam::DVec3`) on the CPU, ECEF / planet-centered | f32 at Earth radius (6.4e6 m) resolves only ~0.5 m |
| GPU positions | Camera-relative f32. Compute `obj_origin_f64 - camera_f64` on the CPU per tile or instance, upload as f32. Vertex data stored relative to the tile origin | Standard "floating origin / RTE" technique. Zero GPU f64 cost |
| Micro/microscope scale | Nested local frames: a grass blade or cell scene has its own origin and unit scale, entered as the camera crosses a threshold | f32 relative precision is ~6e-8 per unit. At 1 m from a local origin that's ~60 nm: fine for cells (~10 um), not for organelles unless the frame is re-centered |
| Depth | **Reversed-Z**, `Depth32Float`, infinite far plane, `CompareFunction::Greater`. Near plane scales with altitude or zoom | Float depth plus reversed-Z gives near-constant relative precision. No `frag_depth` write, so early-Z is kept |
| Logarithmic depth | Avoid | Needs a per-fragment depth write, which kills early-Z and hurts our grass and overdraw budget |
| GPU f64 | Avoid in shaders | Ada FP64 is **1/64** of FP32. RTX 4070 is ~0.35-0.45 TFLOPS FP64 vs ~22-29 FP32 ([Wikipedia GeForce 40][wiki40]). 4070 SUPER figures **UNVERIFIED** but same AD104 ratio. Not available on WebGPU. wgpu `SHADER_F64` is Vulkan-only |
| Emulated double (df64 / two-float) | Allowed for rare cases (orbital mechanics on GPU) | Several times slower than f32 but much faster than native f64 on GeForce. Guard against fast-math reassociation |
| Time | f64 seconds on the CPU, passed as a wrapped f32 offset per frame | Avoids shader animation jitter after long sessions |

---

## 7. Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| wgpu breaking changes every ~3 months (v29 Mar, v30 Jul, v31 Dec 2026) | Certain | Medium | Pin an exact version. Make the quarterly upgrade one dedicated agent task. Wrap wgpu behind a thin internal `gpu` crate so layers don't touch raw wgpu types widely |
| Mesh shaders / RT stay experimental or buggy | Medium | High for grass, vegetation and GI | Build compute-raster and indirect-draw fallbacks first. Use mesh shaders as an optimization. Feature-detect at startup |
| No async compute queue | Certain | Medium (~10-20% GPU overlap lost, **UNVERIFIED** estimate) | Batch compute work, amortize sims across frames. If profiling proves it is the bottleneck, add a hal/ash side-path for a compute queue with semaphore interop (v30 added `add_wait_semaphore`) |
| wgpu CPU overhead at high draw counts | Low if GPU-driven | Medium | GPU-driven rendering: few large indirect or mesh-task dispatches, bindless materials |
| VR not first-class in wgpu | Medium | Medium (later) | Prototype OpenXR early with the `openxr` crate (0.22) + `XR_KHR_vulkan_enable2` + wgpu-hal `Instance::from_raw` / `texture_from_raw` (pattern in the `nightshade` crate). Use `MULTIVIEW`. Keep the renderer view-agnostic (N views per frame) from day one |
| Agents struggle with Rust ownership in a big engine | Medium | Medium | Data-oriented design with plain structs, handles not references, small crates with clear interfaces, `cargo clippy -D warnings` and `cargo test` as gates |
| Shader bugs that naga accepts but that misrender | Medium | Medium | Golden-image tests per layer, plus Vulkan validation layers on in debug CI |
| Web parity expectations creep in | Medium | High (would cripple native) | Write it down: native is the reference, web is a tier with separate fallbacks |
| Driver 580 lacks newer Vulkan extensions (descriptor heap needs 610+) | Certain | Low now | Only relevant to the raw-Vulkan side-path. Upgrade the driver when needed |
| Nsight MCP is Windows-only | Certain now | Low | Use RenderDoc's Python API + wgpu-profiler JSON for agent-readable profiling on Linux. Revisit when Nsight Linux MCP ships |

---

## 8. Open questions

1. **MSRV: resolved.** `cargo info wgpu` reports wgpu 31.0.1 has `rust-version: 1.87.0`, so the installed rustc 1.92 works. Stable 1.100.1 (2026-11-25) is available; pin a toolchain in `rust-toolchain.toml` when the Phase 1 skeleton lands.
2. Has Firefox shipped WebGPU on Linux stable (expected 2026)? It was still Nightly-only as of the 2026-10-02 status page.
3. Do lavapipe in current Mesa and wgpu's experimental mesh/RT paths work together, or must those tests run only on the real GPU?
4. Should we adopt `bevy_ecs` standalone as the simulation ECS, or a lighter custom scheduler? This needs its own research note.
5. Are WESL imports and packaging stable enough for multi-crate shader libraries (one shader package per layer)?
6. How mature are Rust bindings to the Slang compiler API, and does naga's SPIR-V frontend accept Slang output well enough to keep validation in that lane?
7. Is there a wgpu-31-compatible `wgpu-profiler` release, and does `TIMESTAMP_QUERY_INSIDE_PASSES` give stable per-pass numbers on NVIDIA Linux after the v31 fix?
8. VR target runtime: SteamVR on Linux (Monado?) or Windows-first for VR? This affects whether the DX12 backend matters.

---

## Sources (accessed 2026-12-10)

- [feat]: wgpu `Features` docs, v31.0.1: https://docs.rs/wgpu/latest/wgpu/struct.Features.html
- [cl]: wgpu CHANGELOG (v31.0.0 / v31.0.1 dated 2026-12-04, v30.0.0 dated 2026-07-01): https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/CHANGELOG.md
- [rel]: wgpu releases: https://github.com/gfx-rs/wgpu/releases
- v28 mesh shaders (Dec 2025): https://newreleases.io/project/github/gfx-rs/wgpu/release/v28.0.0
- [mq]: wgpu single-queue discussion #5525: https://github.com/gfx-rs/wgpu/discussions/5525
- [moz2002395]: wgpu-hal `texture_from_raw` (wgpu#8512): https://bugzilla.mozilla.org/show_bug.cgi?id=2002395
- [wgpu-ci]: wgpu README CI/software backends table: https://github.com/gfx-rs/wgpu
- Slang releases (v2026.23.1, 2026-12-03): https://github.com/shader-slang/slang/releases
- Slang WGSL target limitations: https://docs.shader-slang.org/en/latest/external/slang/docs/user-guide/a2-03-wgsl-target-specific.html
- Slang in Vulkan guide: https://docs.vulkan.org/guide/latest/slang.html
- rust-gpu releases (v0.11.0, Oct 2026): https://github.com/Rust-GPU/rust-gpu/releases
- RustConf 2026 GPU-as-target talk (LWN, 2026-09-29): https://lwn.net/Articles/1095731/
- WESL overview: https://wesl-lang.dev/llms.txt and https://docs.rs/wesl/
- Bevy 0.20 (2026-10-08): https://bevy.org/news/bevy-0-20/ ; Bevy 0.19: https://bevy.org/news/bevy-0-19/
- [impl-status]: WebGPU implementation status (edited 2026-10-02): https://github.com/gpuweb/gpuweb/wiki/Implementation-Status
- [webdev]: WebGPU in all major browsers (Nov 2025): https://web.dev/blog/webgpu-supported-major-browsers
- [chrome-147]: Chrome New in WebGPU 147-148 (2026-04-22): https://developer.chrome.com/blog/new-in-webgpu-147-148
- Chrome New in WebGPU 144 / 145 / 151-152: https://developer.chrome.com/blog/new-in-webgpu-144 , https://developer.chrome.com/blog/new-in-webgpu-145 , https://developer.chrome.com/blog/new-in-webgpu-151-152
- WGSL CR draft (Jan 2026): https://www.w3.org/TR/2026/CRD-WGSL-20260119/
- ash crate (0.38.0+1.3.281): https://docs.rs/crate/ash/latest ; jay-ash fork: https://docs.rs/crate/jay-ash/latest
- VK_EXT_descriptor_heap: https://phoronix.com/news/vulkan-1.4.340-descriptor-heap ; NVIDIA driver 610+: https://developer.nvidia.com/blog/streamlining-resource-binding-with-end-to-end-support-for-vulkan-descriptor-heaps/
- [nsight-2026.4]: https://developer.nvidia.com/nsight-graphics/getting-started/release-note-v2026.4
- [nsys]: https://docs.nvidia.com/nsight-systems/ReleaseNotes/
- [renderdoc]: https://github.com/baldurk/renderdoc/releases
- [wgpu-profiler]: https://docs.rs/crate/wgpu-profiler/0.27.0 and https://github.com/Wumpf/wgpu-profiler
- OpenXR Rust crate (0.22.0): https://docs.rs/crate/openxr/latest ; nightshade XR example: https://docs.rs/crate/nightshade/0.13.4/source/src/xr/context.rs ; OpenXR + Vulkan: https://docs.vulkan.org/tutorial/latest/ML_Inference/Embedded_Applications/06_scene_understanding_openxr.html
- [wiki40]: GeForce 40 series FP64 ratio: https://en.wikipedia.org/wiki/GeForce_40_series
- Zig 0.16.0 (2026-04-14): https://ziglang.org/news/0.16.0-released/
- Rust-SWE-bench (ICSE '26): https://arxiv.org/html/2602.22764v1 ; LLM code error study: https://arxiv.org/pdf/2608.00661
- Headless/lavapipe CI practice: https://wgpu-py.readthedocs.io/en/v0.19.0/_sources/start.rst.txt

[feat]: https://docs.rs/wgpu/latest/wgpu/struct.Features.html
[cl]: https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/CHANGELOG.md
[rel]: https://github.com/gfx-rs/wgpu/releases
[mq]: https://github.com/gfx-rs/wgpu/discussions/5525
[moz2002395]: https://bugzilla.mozilla.org/show_bug.cgi?id=2002395
[wgpu-ci]: https://github.com/gfx-rs/wgpu
[impl-status]: https://github.com/gpuweb/gpuweb/wiki/Implementation-Status
[webdev]: https://web.dev/blog/webgpu-supported-major-browsers
[chrome-147]: https://developer.chrome.com/blog/new-in-webgpu-147-148
[nsight-2026.4]: https://developer.nvidia.com/nsight-graphics/getting-started/release-note-v2026.4
[nsys]: https://docs.nvidia.com/nsight-systems/ReleaseNotes/
[renderdoc]: https://github.com/baldurk/renderdoc/releases
[wgpu-profiler]: https://github.com/Wumpf/wgpu-profiler
[wiki40]: https://en.wikipedia.org/wiki/GeForce_40_series
