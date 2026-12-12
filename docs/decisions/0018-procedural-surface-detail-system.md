# ADR 0018: Procedural surface detail system (`materials`): no flat surfaces, baked into a virtual texture cache

**Status:** Proposed (the "no flat surfaces" rule itself is an owner decision, 2026-12-11, AGENTS.md hard rule 9; the system design below awaits a spike)
**Date:** 2026-12-11
**Affects:** `materials` (new owner of the system), `terrain`, `terrain-micro`, `geology`, `soil`, later every plant layer; `render-core` (cache pages, feedback pass); budgets (ADR 0017)

## Context

The owner flew the Dive with ground detail on and said the rocks "have no texture, way too flat colours" and that "almost nothing should ever be just a flat colour". Today every surface in `apps/stw` is one albedo per region (terrain, from MODIS) or per block (terrain-micro): flat facets with sharp edges read as low-poly plastic at every distance below about 100 m.

Constraints that shape the answer:
- Hard rule 1: no authored image textures. Detail must come from code (plus measured data where it exists).
- ADR 0009: surface noise is planet-fixed (3D, ECEF-based), not per-region grids.
- ADR 0010: appearance is prefiltered by footprint; nothing may shimmer or pop (pop gate 1e-4).
- Rule 4: finer detail keeps the mean the coarser level shows.
- Cost: evaluating rich procedural detail per pixel per frame is what made terrain-micro 8 to 12 ms on the 4070 SUPER. The same functions evaluated every frame everywhere would blow the budget many times over.

## Decision (proposed)

1. **One shared system in the `materials` layer**, used by every surface layer, instead of each layer inventing its own detail.
2. **Material functions**: pure functions of (planet-fixed position, surface normal, material id, footprint) returning prefiltered albedo, normal perturbation and roughness, with an exact mean-preservation contract per footprint (rule 4) and CPU/GPU parity tests. First set: fractured rock (per lithology from `geology`), soil and sand (from `soil`), weathering rind and oxide stains.
3. **Procedural virtual texturing (PVT)**: the expensive functions are not run per pixel per frame. They are baked on the GPU into a cache of fixed-size pages (for example 128 x 128 texels, BC-compressed or RGBA8 albedo plus RG16 normal plus R8 roughness) addressed by (surface, mip level, tile). A feedback pass records which pages and mips the frame needs; a budgeted number of pages is baked per frame (start: 0.3 ms); missing pages fall back to the coarser mip, which by contract has the same mean, so arrival is invisible. Static terrain and rocks bake once and are reused across thousands of frames; only the camera's new footprints cost anything.
4. **Per-pixel evaluation stays only for what cannot be cached**: sub-texel micro-normals near the camera (below about 1 cm), view-dependent effects.
5. **Budget**: one line in ADR 0017 for "surface detail" (proposal: 0.5 ms lookup plus 0.3 ms bake on the 4070 SUPER), measured before acceptance.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Authored or photo-scanned textures | Forbidden by hard rule 1; also cannot be consistent across scales by construction |
| Evaluate every material function per pixel per frame | Measured: terrain-micro's per-pixel work alone is 8 to 12 ms on the 4070 SUPER; detail would multiply it |
| Triplanar tiling of a few baked noise textures | Cheap, but visible repetition at distance and no exact mean contract; acceptable only as a fallback level |
| Per-layer detail code | Duplicated effort and inconsistent looks between rock, soil and terrain; one system lets every layer gain at once |

## Consequences

- `materials` moves from M0 to a real layer with a spec (materials-0001) and a spike (materials-0002).
- render-core gains a feedback pass and a page cache (VRAM: start with 256 MB, measured).
- terrain and terrain-micro shade through material ids and cache lookups instead of flat albedo.
- Determinism: baked page content is a pure function of the page address (ADR 0006 keys), so caches can be thrown away and rebuilt identically.

## How we would know we were wrong

- The spike cannot keep page misses invisible (pop gate fails while the cache fills), or the bake budget cannot keep up with a 1,000 mph camera (stress path) without visible blur.
- Cache lookups plus fallback cost more than evaluating the cheap functions directly for most of the screen.
- Blind A/B against talus and soil reference photos shows no gain over the flat version at the distances people actually look from.
