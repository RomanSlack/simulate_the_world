# ADR 0011: Light inputs run before material resolve; the light-input contract and cost lines

**Status:** Accepted (2026-12-11, claude-lead under standing delegation). It follows from the no-ubershader rule: every layer owns its materials, so light inputs must exist before material resolve.
**Date:** 2026-12-10
**Affects:** `lighting-gi`, `render-core` (frame graph ordering), `materials` (not yet specced), `water-lakes`, `ocean`, plant layers, `bench` (budget lines), ARCHITECTURE.md section 6

## Context

ARCHITECTURE.md section 6 sketches the frame as: visibility buffer, then material resolve, then volumes, then "lighting (sun shadows, probe/cascade GI, sky light)". That order only works for deferred lighting, where one late pass evaluates every BRDF. The project rules that out: no ubershader (section 6b), and each layer owns its materials (leaf transmission, water, snow, rock). The lighting-gi spec (layers/lighting-gi/README.md, "Outputs") therefore splits the work: lighting computes per-pixel **light inputs** (sun disc visibility, sky visibility and bent cone, prefiltered environment, water reflection) that depend only on depth, geometry and the sky; every material's own resolve pass then evaluates its BRDF/BTDF with them through one Slang module.

Facts this decision rests on:
- Light inputs need only `vis.depth`, `vis.buffer`, `vis.motion`, terrain height pages and the sky; none of them needs a shaded color. The one exception is water reflection, which reflects the *shaded opaque frame*.
- `materials` is not specced yet, so what a resolve pass may read must be fixed now or each material will grow its own shadow and AO estimate (and break lighting spec Decision 4: every occluder scale counted exactly once).
- render-core's frame graph v0 orders passes only from declared resources with a three-phase rule per resource (writers, then read-writers, then readers). Measured in `layers/lighting-gi/tests/gpu.rs::read_only_reflect_is_a_cycle_in_render_core_v0`: with honest declarations (opaque materials write `color.hdr`; `lighting.reflect` reads `color.hdr` and writes `light.reflection`; `water.surface` reads `light.reflection` and read-writes `color.hdr`), the graph reports a dependency cycle, because the read-only reflect lands after the read-write water pass. render-core's README already names the fix ("Ordering limit of v0": an explicit `add_order(before, after)` edge).
- ADR 0010 (appearance prefiltering, Proposed) point 3 already relies on `light.resolved_scale` as the split between lighting-gi's cast shadows and each level's statistical terms; section 3 below is the read contract that makes that enforceable.
- water-lakes-0006 requests `reflect_radiance(pos, dir, roughness)` from lighting (SSR plus a horizon panorama) and says its cost belongs to lighting's line.

## Decision

1. **Frame order (changes ARCHITECTURE.md section 6).**
   ```
   1. generation  2. culling  3. visibility buffer (+ resolve: vis.depth, vis.material_id)
   4. light inputs: lighting.horizon, lighting.sun, lighting.sky, lighting.env
   5. opaque material resolve (each layer's materials, reading the light inputs)
   6. lighting.reflect (reads the opaque color.hdr)
   7. water.surface and other transparent surfaces that reflect (read light.reflection)
   8. volumes (atmosphere, clouds, B6 translucent cells)
   9. post
   ```
   Order is not hand-written: it follows from the declared reads and writes in the frame graph. `lighting.*` light-input passes read `vis.depth` / `vis.buffer`; material resolve passes read `light.*` and write `color.hdr`.

2. **Light-input contract** (owned by `lighting-gi`, crate `stw-lighting-gi`, constants in `stw_lighting_gi::resources`):

   | Resource | Kind | Format | Meaning |
   |---|---|---|---|
   | `light.key` | Shared uniform, CPU-written per frame | `KeyLightUniform`, 240 B | key body direction, angular radius, radiance; secondary body; sky SH9 (provisional until `atmosphere.sky_sh9` exists); sample seed state; frame index, `LightingMode`, spp |
   | `light.sun_vis` | Transient (per frame) | `R16Float` | visibility of the key body's disc, two-sided: min(contact, mid, horizon) x cloud transmittance |
   | `light.sky_vis` | Transient | `Rgba8Unorm` | xy bent normal (octahedral, camera-relative frame), z cosine-weighted sky visibility, w specular cone (cos half angle) |
   | `light.resolved_scale` | Transient | `R16Float` | metres; occluders above it are lighting's, below it the material's statistical term |
   | `light.reflection` | Transient | `Rgba16Float` | radiance reflected by water (water pixels only) |
   | `light.env` | Shared (persistent, may be refreshed over frames) | cube 6 x 64^2 `Rgba16Float`, 7 mips | GGX-prefiltered sky and cloud radiance |
   | `light.horizon_pages` | Shared storage | 16 x u16 per horizon texel, u16 v maps to elevation v / 65535 x pi - pi/2 | horizon elevation per azimuth sector; also read by `water-lakes` |

   Transients are ephemeral per-frame values (ADR 0008 point 2) and are pooled by the graph. Lighting's history buffers are private, not contract.

   **Slang module `lighting`** (`layers/lighting-gi/shaders/lighting.slang`): `key_light(pixel, pos_rel_camera)`, `sky_irradiance(pixel, n)` (any normal, including -n for transmission), `sky_specular(pixel, r, roughness)`, `reflect_radiance(pixel, dir, roughness)`, `resolved_scale(pixel)`. The light inputs are **bind group 1** (descriptor set 1; bindings 0 to 6 as in the module); the material owns group 0. `stw_lighting_gi::Lighting::bind_group` builds group 1 from the pipeline's reflected layout. `canopy_transmittance` is added when plant layers publish leaf area density (lighting spec open question 4).

   **Sample sequences:** `seed4(pixel, frame_index, pass_id, world_seed)` is procgen-core's `seed4` for the key `[pixel.x | pixel.y << 16, frame_index, pass_id]` with the sample index as the stream, under layer id `LIGHTING_LAYER_ID = 0x4C47` ("LG"; provisional, because the workspace layer table referenced by world-state does not exist yet; register it there when it does), sample version 1. Blue noise is a 64 x 64 void-and-cluster mask generated by `build.rs` at build time, never stored in git, shifted toroidally per (frame, pass) by a seed. Rust and Slang are bit-identical (tested).

3. **What a material resolve pass may read:** `vis.buffer`, `vis.depth`, `vis.material_id`, `vis.motion`, `frame.uniforms`, `frame.anchors`, the cluster pools, its own layer's resources, `atmosphere`'s published functions and LUTs, and the light inputs **only through the `lighting` Slang functions**. It writes `color.hdr`. It may **not**: compute its own cast-shadow, contact-shadow or ambient-occlusion estimate for occluders above `light.resolved_scale` (that double-counts occluders, lighting spec Decision 4); read lighting's private history buffers; or sample `light.*` textures directly (the encoding may change behind the functions). Below `resolved_scale` the material's statistical terms (masking-shadowing of omitted octaves, canopy gap fraction, far-field bakes) are the material's job.

4. **Cost lines** (`bench/budgets.toml`, GPU ms p99): `lighting.horizon` 0.10, `lighting.sun` 0.80, `lighting.sky` 0.30, `lighting.env` 0.05, `lighting.reflect` 0.25, all owned by `lighting-gi` (2.0 ms line, 1.50 spent at M2, 0.30 held for probe GI, 0.20 margin). `reflect_radiance` requested by water-lakes-0006 is lighting's `lighting.reflect` (0.25 ms, only when water pixels exist). `water-lakes` and `ocean` own `water.surface` (which calls `reflect_radiance`); each material layer owns its resolve cost inside the 1.5 ms material resolve line. Evaluating a `lighting` function inside a material pass is the material's cost.

5. **Required render-core change:** an explicit ordering edge, `FrameGraph::add_order(before, after)`, so `lighting.reflect` can declare `color.hdr` honestly as read-only. **Interim** (implemented): `lighting.reflect` declares `color.hdr` read-write, which puts it in the same phase as `water.surface` (no edge between them from `color.hdr`), and `light.reflection` then orders reflect before water. This is the same workaround render-core's culled path uses; `tests/gpu.rs::frame_order_light_inputs_before_materials_reflect_before_water` asserts the resulting order with consumers registered first, so registration order cannot be what makes it pass.

6. **Independent of spike S11.** S11 decides whether the mid segment of `lighting.sun` is two raster cascades or ray query. Either way the output is `light.sun_vis`, the pass name and its 0.80 ms line are unchanged, and materials see no difference.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Deferred lighting after material resolve (ARCHITECTURE section 6 as written) | Needs a G-buffer of every material's parameters and one pass evaluating every BRDF: the ubershader section 6b rejects, plus G-buffer bandwidth. Leaf transmission, water and snow each need their own model |
| Lighting evaluated inside every material pass (forward, each material traces its own shadows) | Duplicates the sun and sky estimators per material, multiplies their cost by material count, and makes "each occluder scale counted once" unenforceable |
| Lighting after volumes | Volumes need the shaded opaque frame; opaque shading needs the light inputs. Lighting first is the only acyclic order |
| `light.*` as Shared persistent textures | Wastes VRAM (about 20 MB at 1080p) that the graph can alias; they carry no state across frames (history is private) |
| Group the light inputs in bind group 0 shared with the material | Collides with each material's own bindings; a fixed group 1 keeps the module includable anywhere |
| Leave the v0 graph and always rely on registration order | Fragile across layers: a material registered after water would silently reorder. The explicit edge is cheap |

## Consequences

- ARCHITECTURE.md section 6 must be updated when this ADR is accepted (frame list above).
- `materials` (when specced) inherits section 3 as its read contract; plant layers, water and ocean likewise.
- render-core gains `add_order` (small, local to `graph.rs`); until then `lighting.reflect` over-declares a write to `color.hdr`.
- Light inputs are full-resolution textures written before shading: about 2.07 M pixels x 8 B (sun, scale, sky vis) per frame of bandwidth, small next to the visibility buffer.
- Golden images and determinism hashes use `LightingMode::HistoryFree`; the stub frame hash is already identical across two runs and a process restart (`tests/gpu.rs`).
- A lighting layer id is taken before a registry exists; when the registry lands, `0x4C47` must be entered or changed (changing it re-records lighting goldens only, no world-state impact, since lighting outputs are ephemeral).

## How we would know we were wrong

- A material needs light information that is not a function of depth, geometry and sky (for example, multiple bounces off other materials' shaded colors at M3 probe GI): then a second lighting phase after opaque resolve is needed, as `lighting.reflect` already is.
- `lighting.consistency_luma_bias` or `lighting.irradiance_err` shows double-counted occlusion in a material: section 3's prohibition is not being enforced, or `resolved_scale` is the wrong interface.
- The full-resolution light-input textures cost more bandwidth than the 2.0 ms line allows at 1080p (measure with the real passes).
