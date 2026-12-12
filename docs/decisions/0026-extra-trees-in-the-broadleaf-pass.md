# ADR 0026: Extra tree archetypes and placements in the trees-broadleaf pass

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** trees-broadleaf (pass, archetype and shader contract), trees-conifer (near conifers, stand), apps/stw (wiring)

## Context

The conifer stand (trees-conifer `stand`) draws crowns analytically and fades out between 600 and 1,000 m from the eye (`NEAR_FADE_M`). Nothing draws conifers closer than that, so a walk up the forested west face of Mount Olympus shows broadleaf trees and bare ground and no firs (gallery 2026-12-11/1034). The lead asked for real conifers near the eye (trees-conifer-0020, a minimal 0004): a trunk, whorled drooping branch tiers and needle sprays per species, placed where the stand already puts its crowns.

trees-broadleaf already has everything the near conifers need except the trees themselves: archetype meshes with three LODs, per-frame culling and LOD selection, instanced bark and alpha-tested leaf-card pipelines, sun and sky shading in terrain's shade units, and two published outputs (`vis.depth`, `trees_broadleaf.surface`) that the resolve already composites. Its library and placement are internal (`grow::library()`, `place::place()` on the community field), so another layer cannot add trees to it. A second instancing pass in trees-conifer would duplicate about 500 lines of pass code and a 300-line shader, plus a second surface the resolve would have to composite.

Rule 3 makes one more demand. Each near conifer must sit on a stand crown the stand stops drawing, so CPU placement and the GPU stand must agree exactly on which crowns exist. Today the stand's keep test compares a hash with a continuous probability `pe` (from per-pixel June cover and a noise clump field), which the CPU cannot reproduce bit for bit.

## Decision

1. **Extra trees.** `TreesBroadleaf::new` takes `extra: Option<ExtraTrees>`:

   ```rust
   pub struct ExtraTrees {
       pub archetypes: Vec<grow::Archetype>,   // species = index into `optics`
       pub optics: Vec<SpeciesOptics>,         // leaf refl/trans, leaf shape, leaf length, bark, furrow
       pub place: Arc<dyn Fn(f64, f64, f64) -> Vec<ExtTree> + Send + Sync>, // (lat deg, lon deg, radius m)
       pub radius_m: f64,
       pub fade_m: [f64; 2],                   // handover (outer, inner) from the camera
       pub applied: Option<Arc<dyn Fn(f64, f64, f64, &[ExtTree]) + Send + Sync>>, // told each placement as broadleaf starts drawing it
   }
   pub struct ExtTree { pub base: DVec3 /* ECEF */, pub archetype: u32, pub height_m: f32, pub yaw: f32, pub seed: u32,
                        pub fade_u: f32 /* drawn while under f(distance); negative: always */ }
   ```

   Broadleaf appends the archetypes to its library and the optics to its species table, and calls `place` on its own placement thread with its own anchor (radius `min(radius_m, current radius)`). From there the extra trees are drawn exactly like its own trees: same culling, LOD, pipelines, depth and surface. **Its outputs and their meaning do not change**, so the resolve and every reader of `trees_broadleaf.surface` are untouched. `None` gives today's behaviour, bit for bit.

2. **Needle sprays without a cross-layer shader include.** `LeafShape` gains `Needles = 4`, and `broadleaf.slang` gains its mask: a flat spray with a midrib and needles on both sides, from the same jittered-grid code as the other leaf shapes. Like the other shapes, it is procedural code with its parameters in the species data (leaf length over card edge). The mask lives in trees-broadleaf's own shader. When ADR 0018 (`materials`) provides shared surface detail, the leaf shapes can move there together.

3. **Crown existence and handover (rule 3).**
   - **Near instances are CPU-only integer decisions.** They use the stand's crown lattice: the same 4 m planet-fixed cells, the same `pcg3d` hash and seed, and the same jitter. A cell's crown exists when `(hash >> 24) < q_eff`. Here `q = floor(256 cover)` is computed with integers from terrain's 30 m sRGB8 albedo store and the community's cover table, and `q_eff` is an integer function of `q` and integer clump membership. Existence is bit-identical on every machine, and a test pins it with a golden hash.
   - **Complementary split for the handover.** Each cell also gets `u`, a second integer hash. The stand draws a cell's crown only when `u >= f(d)`; the instance pass draws it only when `u < f(d)`. `f` rises from 0 at the outer fade radius to 1 at the inner one (1,000 to 800 m). No cell is drawn twice, and crowns hand over in place.
   - **Threshold crowns.** The stand's own keep probability comes from per-pixel cover (rendered albedo), which the CPU cannot reproduce. So in the fade band a crown right at the threshold can exist on one side and not the other. That fraction is measured; above 5% it is reported to the lead before going further. Inside the inner radius only instances draw.
   - **Measured (2026-12-12): far above 5%, so the CPU decides in the band.** With a sky control the mismatch was 69 to 93% (not the 3.4% first reported, which counted sky). The per-pixel inputs are not a noisy copy of the CPU's: screen albedo 8% darker at one heading (cover 0.64 vs 0.54) and a much wider spread at another. So broadleaf reports each placement as it applies it (`applied`), the stand uploads those crown cells to a hash table, and within the outer distance the stand keeps exactly the tabled crowns (where the table covers that distance; otherwise its own statistics).
   - **Stand existence beyond 1 km.** It remains a discrete decision from continuous per-pixel values. That pre-existing rule-3 gap is trees-conifer-0022, which depends on a terrain albedo-texel contract.

4. **Rule 4 inside 1 km.** Where the extra trees draw (inside `radius_m`, faded over its outer 20%), the stand stops drawing the crowns that the instances replace. It keeps drawing gap ground, shadows of the drawn crowns, and the crowns of trees too small for an instance. The instance archetypes are fitted to the stand's crown spheroid (radius r, half-length b, centre height hc per form), with seeded height variety of mean square 1, so the mean projected crown area matches the stand's.

5. **Ownership.** trees-broadleaf owns the pass, its shader and both outputs. trees-conifer owns the conifer archetypes (`grow_conifer`), their optics and placement, and the stand's handover. A change to `Archetype`, `Vertex` or the shader inputs is a change to this contract.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Plain cones or ellipsoid impostors in the stand | Breaks rule 9 (flat facets) and reads as toys at exactly the distance the owner looks from (lead, 2026-12-11). |
| A second instancing pass in trees-conifer | Duplicates the pass and shader, and adds a second surface output for the resolve. Two codepaths to keep in step on shading and LOD. |
| Factor the instancing into a shared `vegetation` crate now | The right end state once a third client exists (shrubs, ADR 0018 materials). Today it is a larger refactor of a layer with no active owner. |
| Conifer shader include from trees-conifer into broadleaf.slang | Cross-layer shader include (rejected by the lead). |
| Bit-identical stand and instance existence (GPU reads terrain's albedo texel per crown cell, integer unmix and clump noise on both sides) | Needs terrain's atlas and page table in the stand (a terrain contract change) and changes the stand's look beyond 1 km. Parked as trees-conifer-0022. |
| Independent stand and instance populations in the fade band | Keeps the mean statistically, but crowns pop instead of handing over in place. |

## Consequences

- Near conifers cost broadleaf's pass time and its 2.0 ms trees budget (Valley View profile). The conifer library adds about 16 archetypes. A full stand inside 1 km is denser than riparian strips, so `MAX_INSTANCES` and LOD distances may need retuning. That is measured in trees-conifer-0020.
- trees-conifer depends on the trees-broadleaf crate (archetype and vertex types).
- Beyond 1 km the stand is unchanged, so vv014 must not move (gate). Inside it the stand skips crowns with `u < f(d)`.
- `trees_broadleaf.surface` now carries conifers as well. A rename to an instanced-plant surface can come with ADR 0018.

## How we would know we were wrong

- The close view at the west-face stand fails the lead's gate (no real silhouettes against the sky), or trees cost more than 2.0 ms there.
- vv014 at 6 km moves beyond noise, or the threshold-crown mismatch in the fade band exceeds 5%, or crowns visibly pop while walking through 800 to 1,000 m.
- A third layer (shrubs, krummholz) needs the same hook with a different vertex format or shading model. Then factor the shared instancing crate instead of growing this contract.
