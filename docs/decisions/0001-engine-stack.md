# ADR 0001: Engine stack is Rust + wgpu + WGSL, with Python for offline tools

**Status:** Proposed (blocked on spikes S1 and S2, see journal 2026-12-10)
**Date:** 2026-12-10
**Affects:** everything

## Context

The engine must hit 10 ms frames on an RTX 4070 SUPER, run headless for automated benchmarks, reach VR later, and be written mostly by AI agent swarms. Research: [../research/01-language-and-gpu-stack.md](../research/01-language-and-gpu-stack.md).

## Decision

- Engine in **Rust** (stable toolchain pinned in `rust-toolchain.toml`).
- GPU through **wgpu 31.x**, Vulkan backend as primary. A `wgpu-hal` escape hatch to raw Vulkan is allowed for an individual pass that needs it, behind an ADR.
- Shaders in **Slang** if spike S2 confirms it works through wgpu on the reference machine; otherwise **WGSL** organized with **WESL**. Reason: shader code is the most expensive code to port, so it should not be tied to one GPU API.
- No custom abstraction layer over wgpu until a measured need exists (see ARCHITECTURE.md section 2).
- Offline data pipeline and bench scoring in **Python**. The runtime engine never links Python.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Rust + raw Vulkan (ash) | Highest ceiling, but agents must manage synchronization and memory by hand; GPU hangs are the costliest bugs to debug in a swarm. Kept as the escape hatch |
| C++ + Vulkan | Same ceiling, far weaker compile-time safety for agent-written code |
| Bevy as the base | A game engine with its own scene model; we need a refinement tree, not entities in a scene. Individual crates (e.g. `bevy_ecs`) can still be used |
| Zig, Odin | Smaller ecosystems, fewer GPU and geospatial libraries |
| Browser-first (WebGPU in JS/TS) | Linux browser support is still partial and advanced features (ray tracing, mesh shaders, bindless) are missing. Web becomes a reduced-quality tier later |

## Consequences

- Strict compiler and validated shaders catch many agent mistakes before runtime.
- Single GPU queue in wgpu (no async compute): content generation must be budgeted inside the frame graph.
- Hardware ray tracing and mesh shaders are experimental in wgpu 31: the M2 Dive must not depend on them.
- Two languages in the repo (Rust runtime, Python tools) with a hard boundary: files on disk.

## How we would know we were wrong

A Phase 1 or Phase 2 pass cannot meet its budget because of a wgpu limitation (missing async compute, missing ray query, validation overhead) and the `wgpu-hal` escape hatch cannot fix it.
