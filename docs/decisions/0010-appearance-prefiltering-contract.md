# ADR 0010: Every LOD level of a mass preserves its rendered light response (appearance prefiltering contract)

**Status:** Proposed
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
