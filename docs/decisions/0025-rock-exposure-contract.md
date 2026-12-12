# ADR 0025: Rock exposure contract (`geology.rock`)

**Status:** Accepted (lead, standing owner delegation, 2026-12-12; `--rock` stays opt-in until geology cost meets its slice)
**Date:** 2026-12-11
**Affects:** geology (new, M0 to M1), app resolve, trees-conifer (stand), materials, terrain (albedo; terrain-0022 signs off on decision 6)

## Context

Mount Olympus in vv014 is pale quartzite on everything steep; the engine draws it as tan grass because nothing says where bare rock is (owner, 2026-12-11: "the rock areas need to be way more white, rock-like"). geology-0001 builds a rock exposure field from measured data (layers/geology/README.md):

- per level-18 cell (about 38 m): rock fraction f = min(bare fraction from June HLS NDVI, cliff share of the cell's 1.2 m lidar samples), where the cliff share comes from a structure score q = slope + 0.5 x convexity (cliff bands and ribs over 45 to 50 deg, not the 25 to 38 deg slopes); a fifth of that on unconsolidated units of the USGS geologic map of Utah; the threshold t of q with share(q > t) = f and the spread of q; the lithology; an interim topographic albedo factor k (quartzite only);
- per lithology, a rock albedo end member A_r: for quartzite, chroma from USGS splib07 lab spectra (grey lichen and iron-stained quartz; the purest 30 m cliff cells are tan mixtures with cured grass and soil, b/r 0.50) and brightness from the brightest pure cells of terrain-0022's corrected albedo; other units the median of their purest cells; the rest by least squares.

Three consumers need the same answer per pixel: the resolve (terrain's albedo split into rock and the rest), the conifer stand (no trees on rock pixels, the cell's tree cover kept), and materials (a rock material where it is rock). If each derived rock from slope on its own, they would disagree (the stand's 42 to 55 deg cutoff already disagrees with the field). forest1 proposed a transient screen texture written before the stand (relayed by the lead, 2026-12-11); this ADR settles it.

The measured fact that shapes the contract: terrain's albedo pages are reflectance as the satellites saw each slope (about 10:45 local time in June), not corrected for the slope's illumination. On the quartzite, cells with f > 0.5 read red 0.11 where cos i is 0.3 to 0.5 and 0.18 where it is over 0.85. Olympus's west face is turned from the morning sun, so its 30 m albedo is biased dark by a factor of about 1.5. Rule 4 has to hold against the flat-equivalent albedo, not the shaded one.

## Decision

1. **`geology.rock`**, a transient Rgba8Unorm texture on the `vis.depth` pixel grid, written by the pass `geology.rock` (compute, reads only `vis.depth`), before the resolve and the stand:
   - x: e, the rock cover of the pixel's footprint (0 to 1), read from the cell's 16 x 16 lidar rock margins (2.4 m sub-cells, 4 bits of q - t, the structure score q of the 1.2 m lidar over the cell's threshold, positive on the round(256 f) rock sub-cells, plus a per-cell edge offset), prefiltered by footprint (ADR 0010): below two sub-cells the zero contour of the bilinear margin plus the offset and planet-fixed edge noise, antialiased over the footprint and continuous through cell borders; box means of the margin signs over 2^k sub-cells above; the cells' bilinear f beyond one cell. (A screen-space score from the depth buffer was tried first and dropped: at 6 km the drawn mesh is flat at pixel scale, so slope and convexity from depth could not see the lidar's structure, and cover ran 1.45x the field fraction);
   - y: f, the cell's rock fraction (bilinear between cell centres);
   - z: (lithology id | k code << 4 | rest class << 7) / 255; lithology ids are `stw_geology::LITHOLOGY`; k = 0.76 + code x 0.08, code 0..7 (`stw_geology::topo_factor`; code 3 is k = 1, which field v2 carries everywhere since terrain-0022's corrected albedo merged). Rest class 1 (stand on rock, 2026-12-12): bedrock on the cliff band whose non-rock part is conifer crowns over rock ground; its f is the rock share of the sunlit part from mixture analysis with rock, conifer canopy (`index.json` conifer_canopy_rgb, `Geology::end_members` slot 0) and shade members, `rock_unmix` returns `stand_on_rock` and `gap` = a_rock (the colour between crowns), and the stand unmixes its cover against that gap instead of the ground matrix. Class 0 keeps a ground rest;
   - w: 0 where the field has no data (no rock, every consumer behaves as before), else 1, or the measured tree cover encoded below 1 (decision 7).
   Box means of the margin signs are exact area means, so the cell mean of e is f from two sub-cells up, and the edge offset makes the near contour's mean f in expectation (rule 4, checked per cell by `tools/check_margins.py`: 0.003 mean absolute error); renders check it on screen (`tools/rock_cov.py`).
2. **A_r per lithology as a uniform**: `stw_geology::Geology::end_members` ([[f32; 4]; 9], linear rgb, w 1 where measured). Consumers copy it into their own uniforms. A transient channel would cost bandwidth for a value that is constant per lithology.
3. **The unmixing rule** is one Slang function, `rock_unmix(rk, rho, ends)` in `layers/geology/shaders/rock_unmix.slang`, included by every consumer (the resolve, the stand), so they cannot drift (forest1's review). With rho the pixel's terrain albedo as measured:
   - rho = f A_r / k + (1 - f) a_rest: k corrects only the rock part (canopies are not Lambertian; terrain-0022 corrects them per community);
   - f_eff = min(f, 0.97, the largest f that keeps rho - f A_r / k at 15% of rho in every channel), e_eff = e f_eff / f;
   - a_rest = (rho - f_eff A_r / k) / (1 - f_eff);
   - f = 0, no field data (w = 0) or no end member: not valid, e = f = 0, a_rest = rho.
4. **Composite** (forest1's review): the pixel is split, never lerped over the mixed albedo (that would count rock as e squared under a stand). The resolve draws e_eff T_rock + (1 - e_eff) lerp(T_rest, S, w), with T_rock and T_rest terrain's shading at A_r and a_rest. The stand reads `geology.rock`, unmixes its own ground albedo as a_rest, and writes w as its share of the non-rock part; neither side divides. Its slope cutoff goes where the field is valid and stays as the fallback outside the field. Until the stand does this, the resolve's interim moves the stand's whole-cell cover onto the rest, w / (1 - f_eff) capped at 1 (labelled interim in `app.slang`).
5. **Materials** (2026-12-12): the rock material is a materials function, `quartzite_eval` in `layers/materials/shaders/include/quartzite.slang` (ADR 0018), evaluated by geology's pass `geology.rock_material` (compute, after `geology.rock`, reads `vis.depth` and `geology.rock`) on pixels with e > 0 and lithology quartzite-sandstone. It writes `geology.rock_albedo` (Rgba16Float: rgb the rock's albedo ratio, area mean 1, w 1 where evaluated, rgb 1 and w 0 on other pixels where `rock_unmix` is valid; not written where it is invalid, so consumers read it only where `rock_unmix` returns valid, amended 2026-12-12 for cost) and `geology.rock_normal` (Rgba16Float: the rock's shading normal, ECEF). The resolve multiplies T_rock's albedo by the ratio and shades the rock part with that normal over terrain's weights. Beds and joints are planes of a regional attitude (geology constants: joints from the lidar cliff strike, the bed dip provisional), their camera phases reduced in f64 on the CPU; the octave seeds come from `stw_materials::quartzite_seeds` (CPU), because computing them in the shader crashed the L40S driver's compiler. Other lithologies keep the flat end member until they get a material.
   Class 1 f (2026-12-12, lead): the shade member is split 0.75 to rock, f = (a + 0.75 s) / (a + b + s), calibrated to the vv014 photo's hand count (about 0.5 on the west face), not measured.
6. **k is interim.** The topographic correction belongs to terrain's albedo pages (terrain-0022: per band and per community, SCS+C). Until those pages are corrected, geology carries k in the field for quartzite only (k = 1 elsewhere) and it ships behind `--rock`; once terrain publishes corrected albedo, k is removed (code 3, k = 1, and a field format bump).
7. **Measured cover from lidar** (amendment, 2026-12-12; drafted by geology, encoding agreed with trees-conifer and the lead; accepted with the merge that implements it). Single-window calibrations of the class 1 fraction from satellite albedo failed on an independent window (rgb mixture and NDVI fits: biases from -0.03 to +0.18 depending on the slope's illumination at the overpass; `layers/geology/experiments.jsonl`), so where 3DEP lidar exists the rock and canopy shares come from it per cell (data-pipeline-0011, `$STW_DATA/derived/geology/lidar_canopy/v1/`):
   - **Source:** per 38 m field cell, from 1 m canopy heights over the centre +-19 m (map view): tree = share of 1 m columns whose highest multi-return point is above 3 m (single returns above 3 m are rock steps); bare = share at or below 0.5 m. Measured for every rock-bearing cell of the run (lithology >= 2, f > 0), class 1 or not. A cell counts as not measured where its lidar coverage is 0.5 or less, or where more than 10% of its 5 m blocks have a ground offset more than 1 m off the tile's (DTM epoch mix).
   - **Rock fraction:** on measured class 1 cells, f = bare (an upper bound on rock: bare includes grass and soil under 0.5 m). The 0.5 to 3 m shrub share is neither f nor tree cover: it is the class 1 rest's low layer (geology's green-rest work). Elsewhere f is as before, except class 1 cells within 3 cells outside the lidar area: they take the local bias (bare minus mixture f, a Gaussian mean of sigma 1 cell over measured class 1 cells) faded out linearly with distance, because the mixture's f ran 0.06 to 0.15 below the lidar's just across the edge (a step along whole cells; across the edge the mean step goes from +0.158 to -0.044 and the mean neighbour difference from 0.221 to 0.114, against 0.106 between measured neighbours).
   - **Field:** a side file `C18.cover` beside the masks, one u8 per cell for each page with any measured cell (4 KB per page, a page slot in the directory, none for pages without lidar): 0 not measured, 1..255 measured tree cover c = (v - 1) / 254. The cell word is unchanged. Coarser levels carry the area mean of the four children where all four are measured, else 0, so the fallback switches on whole parent cells (rule 4).
   - **Texture:** `geology.rock`.w carries the cover. w = 0: no field (as before); w = 1: field, cover not measured; w = (1 + round(253 c)) / 255, in [1/255, 254/255]: measured cover (exact in Rgba8Unorm, steps of 1/253). Consumers test validity as w > 0 (was w >= 0.5). The pass samples c bilinearly between cell centres, blending only measured neighbours (an weights are renormalised over the measured neighbours); where the pixel's own cell is unmeasured it writes w = 1. A 4 m crown therefore never straddles a cover step inside the lidar area, and the lidar edge is a whole-cell switch.
   - **Decoding** stays in the shared include: `RockMix` gains `bool cover_measured` and `float cover`. The stand uses c as its map-view cover where measured (its slope conversion, trees-conifer-0026, applies after it, and the view-mean factor still pins the cell mean) and keeps solving cover from the albedo where not.
   - **Acceptance gates** (lead): no visible step in tone or crown density at the lidar / albedo boundary on vv014 and one oblique (if there is one, the switch is blended over a few cells instead of per whole cell); the measured cost of the extra read; the default view unchanged without `--rock`.

## Amendment 1 (Accepted 2026-12-12 with trees-conifer-0024; forest1, agreed with rock1 and the lead): rest class 1 composite

Decision 4's split, e T_rock + (1 - e) lerp(T_rest, S, w), is wrong on rest class 1 (`stand_on_rock`). There the stand's own gaps are already rock, so every crown is diluted by (1 - e): a dark crown pixel shows e T_rock + (1 - e) crown, olive-grey instead of dark on pale rock. This is the soft olive tint on the vv014 face, and the drop in 0024's local contrast.

On class 1 pixels, when the stand draws at full weight (near and cliff fades 1), the composite is instead:

    out = lerp(T_rock, S, a)

- T_rock is the rock part's shading for the whole pixel: A_r through the material's albedo ratio and normal (`rock_albedo`, `rock_normal`), with sun_vis and the sky factor, exactly as the rock part is shaded under decision 4. There is no T_rest on class 1, because the rest is that canopy.
- The stand solves its crowns for the whole pixel's albedo, `rock_unmix`'s albedo e A_r + (1 - e) a_rest, over rock ground at A_r (`rock_stand_cover` per pixel, with no clumps on rock). Cover is 0 on bare-rock pixels, c_r on the rest, and solved at mask edges. Crowns therefore land on the mask's non-rock sub-cells (ledges, cracks).
- S and a are crowns and their shadows over the rock.
  - Statistics: a = (1 - gv) + (gv - kg) ds, and S a = the visible crowns' radiance. Here gv is the visible ground, kg the visible sunlit ground, and ds the direct share of the rock's radiance.
  - Explicit crowns: a crown pixel has a = 1 and S = the crown. A shadowed rock pixel has a = ds and S = 0, so the shadow removes the direct light. A lit rock pixel has a = 0.
- The stand marks these pixels with alpha -1 - a in `trees_conifer.stand`. Below full weight it writes decision 4's split as before, so the fades are unchanged.
- Gating is unchanged. Only `--rock` with `--forest` changes. `--no-rock` output is byte-identical. The coverage debug (`--rock-debug` coverage) still counts e.

Rule 4: `class1_crowns_over_rock_keep_the_cell_mean` (stand/tests/model.rs) holds the cell mean of the new composite to the old split within 0.1%, with binary masks and with half the pixels at mixed e. A fixed (1 - e) c_r per pixel failed this (-5.8%, because the crowns' albedo is not linear in cover). Measurements at vv014 and the flicker check are logged in trees-conifer-0024.

Known limits:
- A crown's shadow falls only on pixels the stand draws, so bare-rock pixels (e = 1) next to a crown get none. That loss is small at 6 km and should be revisited if close views show it.
- The rock's sky term under a shadow is not occluded by the crown.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A Slang function of position and footprint (`geology_rock(p, fp)`) included by each consumer | Each consumer pays the 4-cell lookup and the fbm again (0.19 ms per evaluation at 1920 x 1285 on the L40S) and binds the field buffers; the transient is written once. Kept as an option for consumers off the pixel grid (instances, CPU), where `RockField` serves the CPU side. |
| R16F with e only (forest1's minimum) | The stand also needs f (to keep cover) and the lithology (A_r); Rgba8 carries all three in the same 4 bytes per pixel. 8-bit e is enough: it is a footprint mean already. |
| Each layer derives rock from slope | Disagreement between layers (the stand's 42 to 55 deg cutoff vs the field); no measured data. |
| Brighten rock to match the photo | Tuning colour to one photo before the camera and exposure are settled; the k correction is measured physics and gets most of the way. |

## Consequences

- One rock answer for every layer; rock is data-driven (NDVI, lidar slope, geologic map) and consistent from the 38 m cell to the pixel.
- The stand, materials and resolve depend on `geology.rock` existing (a 1 x 1 stand-in with w 0 when `--rock` is off).
- Cost: `geology.rock` 0.19 ms p50 at 1920 x 1285 on the L40S (shared lock, not a timing run). Proposed slice in the Valley View profile (ADR 0019): 0.15 ms on the reference machine after the next optimisation (half-resolution slope term or fewer octaves).
- The field covers the HLS box (73 km around Salt Lake City); elsewhere w = 0.

## How we would know we were wrong

- The rock region's CIELAB at the solved vv014 pose (in radiance at fixed exposure) stays more than 5 dE from the photo's rock after k and the rock material: the end members or the fraction are wrong.
- Rule-4 check: 30 m block means of the resolved albedo drift more than 2% from rho_k at any distance.
- The stand needs per-pixel A_r variation (e.g. lichen) that a per-lithology uniform cannot carry.
