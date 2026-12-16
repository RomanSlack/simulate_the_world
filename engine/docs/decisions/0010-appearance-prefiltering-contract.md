# ADR 0010: Every LOD level of a mass preserves its rendered light response (appearance prefiltering contract)

**Status:** Accepted (2026-12-11, claude-lead under standing delegation), including Amendment 1 at the end of this file. The pop threshold (1e-4 on resolved frames) stays provisional until the blind study.
**Date:** 2026-12-10
**Affects:** `ecology`, `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers`, `ground-litter`, `terrain`, `terrain-micro`, `soil`, `snow-ice`, `clouds`, `materials`, `lighting-gi`, `wind`, `plant-motion`, `render-core`, `bench`; spikes S10, S12, S13. Amends ADR 0002 point 4 (proposed below).

## Context

Forests, meadows, shrubland, gravel, scree, snow and clouds are masses: aggregates of elements that are drawn individually up close and statistically far away. ADR 0002 point 4 requires that "aggregating the children reproduces the parent (height, coverage, mean albedo, normal distribution, transmittance)". For masses that list is measured on the wrong things and misses three effects ([research 07](../research/07-appearance-prefiltering.md), sections 1 and 2):

- **Aggregate brightness is not mean albedo.** S7 measured unresolved roughness darkening every terrain split by 0.14 to 0.22 8-bit levels (-3.0 levels over 20 levels) with mean albedo unchanged.
- **Coverage depends on direction.** A fir stand (LAI 6, clumping 0.6) shows 16.5% of its floor at nadir and 0.1% at 75 degrees from vertical (computed).
- **Camera and sun visibility are correlated (hotspot).** At the antisolar point the same stand's sunlit visible ground is 8x the uncorrelated value; measured hotspot half-widths are 1 to 5 degrees over forests (Bréon et al. 2002), 16 to 80 px on our screen.
- **Masses move.** Wind is displacement near and orientation change far; freezing or keeping sub-pixel motion each produce visible errors.

S12 (forest) and S13 (meadow) are building LOD chains now, S10 the ground, and `ecology` has specced the far-field material. Without a shared rule each will invent its own tolerances and its own idea of what "consistent" means, and the handoffs between layers (trees over understory, snow under canopy, grass over gravel) will not line up. The research shows one list of statistics cannot fit all masses (gravel has no transmission, clouds have no hotspot of this kind), but one form of contract can.

## Decision

### Definitions

For a footprint A and directions to the sun omega_s and camera omega_v, with the mass in A and the background behind or below it:

- **R_A(omega_s, omega_v)**: footprint-mean reflected radiance per unit solar irradiance, all internal shadowing and scattering included.
- **C_A(omega_v)**: fraction of camera rays stopped by the mass (1 - C is the view gap fraction).
- **T_A(omega_s)**: fraction of the solar beam reaching the background.
- **J_A(omega_s, omega_v)**: fraction of the background both visible and sunlit.

A **level** is one representation of a mass (explicit elements, pruned elements, volume, analytic primitive, material). The **switch distance** of a level pair is where the engine hands one to the other.

### Common core (every mass)

1. **Response preservation.** At each level's switch distance, the step between adjacent levels in rendered mean luma of the mass's pixels is at most **0.5 8-bit levels** (16 x 16 block means, S7 method); the cumulative drift over The Dive is at most **2 levels**. Each level's R matches a brute-force reference within **3% mean and 8% at the worst direction** of the bench direction set (research 07, section 11).
2. **Measured on rendered output, never on parameters.** Consistency tests render both levels (or the level and the reference) with the layer's real shading and lighting-gi's inputs. Averaging input parameters is a method, not evidence.
3. **Every occluder scale counted once** (lighting-gi Decision 4): above `light.resolved_scale` shadows are cast by lighting-gi; below it the level's own statistical terms (masking-shadowing, T, J) shade. A mass's own receivers are shadowed by the same level the camera sees, so camera and sun see consistent occluders.
4. **No baked lighting.** No level stores sun direction, sky radiance, time of day or season-dependent lighting. Levels store structure and optics (NDF moments, phase functions, gap and recollision statistics, albedos) and are shaded at runtime. Bakes should keep structure separate from element optics where the physics allows (canopy spectral invariants), so phenology, snow on foliage or a colour change does not force a rebake.
5. **One representation per element at full weight.** An element is either explicit or inside an aggregate, never both; aggregates hold the residual (ecology rule 7 generalized). Two full representations are never alpha-blended.
6. **Transitions by integer hash.** Which elements are explicit at a blend factor b is `hash(element key, layer, stream) < b` in integers, with area (and where needed contrast) compensation of the survivors (Cook et al. 2007). Continuous parameters of an aggregate (voxel mip, LAD, tilt) morph continuously over a stated distance range.
7. **LOD state is a pure function of camera state and time.** No hysteresis or history in level selection, so the reverse Dive reproduces the forward frames (`dive-grass-to-orbit`). Temporal reuse may smooth noise, but every level's history-free frame must pass the core gates.
8. **One wind function.** Every level reads `wind`'s single (position, time) function with octaves cut by its own footprint. Far levels express wind as a change of element orientation distribution (mean bend and its variance); displacement may stop only when its projected amplitude is under 0.25 px and the orientation response is carried by the aggregate.
9. **Derived, not tuned.** Each level is computed from the level below or from the same generator statistics by a documented prefilter. Fits are against brute-force renders of the finer level, never against satellite or photo data (ecology rule 5 generalized). Hand-tuned constants per level are not allowed.
10. **Temporal stability.** With wind, a level's frame-to-frame luma change in excess of a supersampled temporal reference is at most 0.5 levels mean and 2 levels at p95 (provisional until the first measurement).

### Statistic sets (each mass declares one in its layer README)

| Set | Masses | Additionally preserved, each with a metric |
|---|---|---|
| **Surface** | terrain detail, soil, gravel, scree, rock, snow surface, bark, leaf and blade surfaces | NDF moments of all omitted relief (LEAN/LEADR form), masking-shadowing consistent with the current light (Smith form), opposition (shadow-hiding) lobe for particulate surfaces, mean albedo as exposed |
| **Porous** | forest, shrubland, meadow, litter layers | C(omega_v) and T(omega_s) within 0.01 absolute or 5% relative; J at the hotspot within 10% and its half-width within 25% (provisional); clumping; element phase function (leaf angle distribution); multiple scattering; back-lit transmission; block-contrast ratio 0.9 to 1.1 |
| **Medium** | clouds, fog, snow interior, B6 cell interiors | Directional transmittance (not density) after octave removal, phase function, single-scattering albedo; reflectance and transmittance deltas between bands |

### Verification (bench)

- **Near bands (to about 1 km):** view reference = same camera, finest level everywhere, 64 to 256 jittered samples per pixel, HistoryFree lighting.
- **Far bands:** tile reference = periodic tile of the finest affordable level rendered as an in-silico goniometer over the direction set of research 07 section 11 (sun zenith 20 to 75, view zenith 0 to 85, three azimuths, a 0.5 degree ring around the hotspot), compared on R, C, T, J. The reference renderer is validated once on a RAMI-IV scene.
- **Per handoff:** S7's `pop_luma` (pixels above 2 levels at most 1e-4, p99 over frames), `prefilter_step_luma`, `prefilter_abs_err`, and the set's metrics, named `<layer>/<metric>`.
- Thresholds marked provisional are reset to about twice the measured reference noise after the first spike run (S12, S13, S10), by a PR that cites the run.

### Amendment to ADR 0002 (proposed with this ADR)

Point 4 currently reads: "Every generator satisfies the consistency contract: aggregating its children reproduces the parent (height, coverage, mean albedo, normal distribution, transmittance) within a tolerance its tests enforce." Proposed replacement:

> 4. Every generator satisfies the **consistency contract**: aggregating its children reproduces the parent within a tolerance its tests enforce. Geometric quantities (height, coverage) are compared directly; appearance is compared on the **rendered light response** of the footprint (reflected radiance, directional coverage, sun transmittance and joint sun-view visibility as functions of direction, and temporal response under wind), not on input parameters, as specified by ADR 0010.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep ADR 0002's parameter list (mean albedo, normals, coverage, transmittance) | S7 showed parameter-equal levels differing by 3 levels of brightness; it has no directional coverage and no hotspot |
| One list of statistics for every mass | Over-constrains surfaces (gravel has no transmission) or under-constrains canopies (direction-dependent gaps, hotspot) |
| Each layer defines its own consistency rule | Handoffs between layers (trees over understory, snow under canopy, grass over gravel) would not compose; tolerances would drift apart |
| Perceptual metric only (FLIP, LPIPS, judges) | No metric is validated on landscapes yet (ARCHITECTURE section 9); S7's geometric gate passed while shading pops were visible. Physical statistics are measurable now; perceptual gates stack on top later |
| Allow baked lighting in far levels (impostors with baked sun) | The sun moves (time slider, golden-path dates); baked lighting makes every date a rebake and breaks lighting-gi's single light path |
| Allow cross-fading two full representations | Coverage of two blended layers is 1 - (1 - a)(1 - b), not a lerp: brightness and gap fraction step during every fade |
| Hysteresis in LOD selection to avoid flicker | Makes frames path-dependent, so the reverse Dive differs; smooth morph ranges solve flicker without state (S7 geomorph: 700x less popping) |

## Consequences

- S12, S13 and S10 have one definition of "consistent", one set of thresholds and one reference method; their results are comparable and composable.
- `ecology` keeps its linear far-field material but needs a hotspot-capable kernel (Ross-Li-Maignan or a structure-derived hotspot kernel) to pass the porous J gate; bakes come from brute-force tile renders.
- `terrain` and S10 must add omitted slope variance and masking-shadowing to coarse shading (fixes S7's drift); `clouds` must correct extinction for dropped octaves and test transmittance between bands.
- `wind` must publish a footprint-band-limited function before any animated mass reaches M2.
- `bench` must build a tile goniometer harness and per-handoff renders with the previous selection (render-core already double-buffers selection).
- Octahedral impostors with baked lighting are excluded; impostors storing only structure (albedo, normals, depth, thickness) remain allowed if they pass the gates, including J.
- Cost: references are expensive (offline tile renders per community state and level pair); the 0.5-level step gate may force wider morph ranges or more levels than a spike would choose on cost alone. That is the intended trade.

## How we would know we were wrong

- A mass passes every gate here and still pops or looks inconsistent to humans in the blind study (the statistics are incomplete: add one).
- No affordable level chain for forest or meadow can meet the 0.5-level step and the J gate within the frame budget after S12 and S13 have tried (then relax with a measured perceptual threshold, not by dropping the statistic).
- The tile reference and the view reference disagree by more than the tolerances on the same scene (the far-band method is invalid).
- A mass fits none of the three statistic sets (add a set rather than stretch one).

## Amendment 1 (2026-12-11, Proposed with ADR 0017)

**Why now.** S12, S12b, S13, S13b and S14 have run against this ADR. Three questions came back that the text above does not answer, and the lead decided all three on 2026-12-11 (recorded in `tasks/spikes/s12c-forest-raster-renderer.md`, "Lead decisions carried in"): whether a visibility cache keyed by sun direction counts as baked lighting, on which frames the pop gate is measured, and what represents a tree between 1 and 10 km. This amendment writes those decisions into the contract and reconciles the documents that disagree (explainer `docs/explainers/massive-vegetation.md` section 10, items 3, 6 and 9). Points not listed here are unchanged.

### 1. Rule 4 clarified: visibility caches keyed by light direction are allowed

Rule 4 forbids stored lighting. It does **not** forbid caching visibility, as long as no radiance is stored. Added to rule 4:

> A level may cache **visibility**: dimensionless fractions (sun or sky transmittance, gap probability, horizon elevation) as a function of the level's structure and of a direction, including the current sun direction or a set of direction bins. It may not store radiance, irradiance, sky or sun colour, time of day, or anything that changes when only the light's colour or intensity changes. Radiance is applied at runtime from lighting-gi's inputs.

Examples this covers: S12b's light atlas (per-voxel sun transmittance in 8 local sun azimuths and sky visibility per variant, re-baked when the sun moves) and lighting-gi's horizon pages (horizon elevation in 16 azimuth sectors per texel, independent of the sun).

**Required error report.** A layer that uses such a cache publishes, in its README metrics, `<layer>/viscache_err` with three parts:

1. **Cache error:** the level with the cache against the same level with exact per-pixel visibility, mean and worst luminance error over the bench direction set (including low sun and sun behind the camera). This error is inside the level's rule 1 tolerance (3% mean, 8% worst against brute force), not added on top. S12b's known values: -6 to -14% at 30 to 200 m for low and back sun.
2. **Context error:** where the cache assumes an average context (S12b: the mean stand around a variant), the measured difference from the real context, and the distance inside which exact evaluation replaces it (S12b: real neighbours differ by up to 2.3x in sun and 1.5x in sky; per-pixel cones inside 10 m; +70% at 0.3 m without them).
3. **Staleness and update cost:** the sun angle step at which the cache is updated, the luminance error at the largest step, and the amortized update cost inside the owning layer's budget (ADR 0017; S12b's full rebake took 0.45 s on the L40S, so updates must be incremental and time-sliced).

### 2. The pop gate for sub-pixel elements is measured on resolved frames; the threshold is 1e-4

**On which frames.** For levels whose elements are sub-pixel (needles, blades, leaves, pruned survivors), `pop_luma` is measured on **resolved frames**: each frame is the mean of K = 8 renders at the same camera and time with a fixed set of sub-pixel jitter offsets (S12b `pop --pspp 8`), which is what temporal accumulation converges to. As in S7, the frame is rendered twice, once with the current and once with the previous frame's level selection, with the identical jitter set and sample seeds, so the difference is caused by selection alone. Single-sample frames are still reported but not gated.

Reasons: at one sample per pixel the metric measures aliasing, not level changes. S12b measured that per-element fades double the 1 spp pop (2.0e-2 to 4.9e-2 p99) while cutting it about 4x on resolved frames (mean 2.9e-2 to 6.8e-3; 16x in the 30 to 100 m band), and the engine displays temporally accumulated frames (render-core TAAU). Because the resolved frame is defined from fixed jitter at one instant, it uses no history, so rule 7 (LOD state and gated frames are history-free) still holds.

**Threshold, stated once:** the fraction of pixels whose resolved luminance changes by more than 2 8-bit levels because of selection is **at most 1e-4, at p99 over frames**, for every mass and every handoff. This is the number in S7 and in "Verification" above. The "2% of pixels" in the S13b task (`tasks/spikes/s13b-meadow-cost-and-handoff.md`, acceptance criterion "popping under 2 levels in at least 98% of pixels") and in the S13b README tables is superseded.

Why 1e-4 and not 2%:

- At 100 frames per second, a 2% per-frame pop fraction means each pixel pops on average twice per second: continuous shimmer over the whole mass, which is the defect the gate exists to stop. At 1e-4, a given pixel pops about once per 100 s.
- 1e-4 is reachable for continuous transitions: S7 measured terrain with geomorphing at 2.4e-6. No vegetation level reaches it yet (S12b resolved alpha fades: 4.2e-2 p99, band means 6.2e-4 at 30 to 100 m to 1.5e-2 at 3 to 10 m; S13b's analytic coverage splat 5.7% at 1 spp), and the measured trend points to how: fades work best where elements are smallest, and analytic coverage turns a small width change into an equally small pixel change.
- One threshold keeps forest, meadow, shrubland and terrain comparable, which is the purpose of this ADR.

It stays **provisional** under "Verification" above: reset to about twice the measured noise of the resolved reference after the first engine runs, and relaxed only by a measured perceptual threshold from the blind study (texture masking in foliage may justify it), never by dropping the statistic ("How we would know we were wrong", second point).

### 3. Trees between 1 and 10 km: the stand material, handed off tree by tree at about 1 km

**Decision (lead, adopted 2026-12-11):** from about 1 km out, a forest is drawn as a **stand material**, not as individual trees. Inside about 1 km, trees are individual representations.

- **What the stand material is.** `ecology`'s far-field material for the stratum set that includes trees (ecology rules 5 to 7): a reflectance function of sun and view direction plus coverage, baked from brute-force renders of the plant layers' own trees. S12's F is the spike form of it. Measured: S12b with F alone from 1 km is within 5.4% mean luminance of brute force at 1 and 4 km for all three suns; the 4 km band costs 0.06 ms p99 (L40S) against 12.9 ms with per-tree volumes to 2.5 km and 62.8 ms in S12.
- **Per-crown texture is required.** F has no per-tree texture: block contrast 0.66 to 0.85 at 1 km against the porous set's 0.9 to 1.1. The adoption carries a per-crown contrast term (S12b's proposal: a stand height-field shell, one ray-heightfield intersection per pixel against a canopy-top map built from instance positions, about 0.5 ms estimated, not built). Until it exists, block contrast at 1 to 4 km is a known failing metric, reported every run. If no contrast term passes within ADR 0017's B2 budget, the switch distance moves out to where F passes contrast; it is not hidden by a per-level tuning constant (rule 9). Owner of the contrast term (ecology, which has the realized instances, or the plant layer, which has the crown shapes) is open.
- **Handoff.** At about 1 km each tree becomes explicit by integer hash (rule 6) and the stand material keeps only the residual of trees not yet explicit (rule 5; ecology rule 7). The linear 500 m to 1 km cross-fade of two full representations in S12 and S12b violates rule 5 and is not carried into the engine.
- **No per-tree impostors at 1 to 10 km.** The plan has none: the stand material covers that range. Structure-only impostors (albedo, normals, depth, thickness, no light) remain allowed by the Consequences above as a candidate for the first per-tree level inside about 1 km (S12b path 2), as does the conifer spec's analytic crown proxy; S12c measures which is cheaper.
- **How the other documents change:** ARCHITECTURE section 3, B2 row (was "trees as impostors or voxel aggregates", "aggregates cross-fade to per-tree meshes"); `layers/trees-conifer/README.md`, B2 and B3 rows (was a crown proxy from 10 to about 1.5 km); `layers/ecology/README.md`, B2 row (was "trees cross-fade to per-tree impostors"). S12's per-tree volumes to 2.5 to 4 km are superseded by S12b's result.
- **Not settled here:** the near-field switch distances (the conifer spec's explicit needles inside 25 m against S12's full needles inside 1.3 m and pruned needles to 21 m). They are cost-driven and S12c measures them.

### Path to acceptance

With this amendment, the open points raised by the spikes are answered. What acceptance still needs: the lead's confirmation of points 1 to 3 as written (the decisions are the lead's; the wording here is not yet reviewed), and of the ADR 0002 point 4 replacement above. Thresholds marked provisional stay provisional after acceptance and are reset by PRs that cite measured runs, as "Verification" says.
