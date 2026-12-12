# ADR 0025: Rock exposure contract (`geology.rock`)

**Status:** Proposed
**Date:** 2026-12-11
**Affects:** geology (new, M0 to M1), app resolve, trees-conifer (stand), materials, terrain (albedo)

## Context

Mount Olympus in vv014 is pale quartzite on everything steep; the engine draws it as tan grass because nothing says where bare rock is (owner, 2026-12-11: "the rock areas need to be way more white, rock-like"). geology-0001 builds a rock exposure field from measured data (layers/geology/README.md):

- per level-18 cell (about 38 m): rock fraction f from June HLS NDVI (bare fraction) times the share of the cell's 1.2 m lidar slopes that are steep, zero on unconsolidated units of the USGS geologic map of Utah; the cell's slope mean and spread; the lithology; a topographic albedo factor k;
- per lithology, a rock albedo end member A_r from linear unmixing of terrain's 30 m albedo against f.

Three consumers need the same answer per pixel: the resolve (terrain's albedo split into rock and the rest), the conifer stand (no trees on rock pixels, the cell's tree cover kept), and materials (a rock material where it is rock). If each derived rock from slope on its own, they would disagree (the stand's 42 to 55 deg cutoff already disagrees with the field). forest1 proposed a transient screen texture written before the stand (relayed by the lead, 2026-12-11); this ADR settles it.

The measured fact that shapes the contract: terrain's albedo pages are reflectance as the satellites saw each slope (about 10:45 local time in June), not corrected for the slope's illumination. On the quartzite, cells with f > 0.5 read red 0.11 where cos i is 0.3 to 0.5 and 0.18 where it is over 0.85. Olympus's west face is turned from the morning sun, so its 30 m albedo is biased dark by a factor of about 1.5. Rule 4 has to hold against the flat-equivalent albedo, not the shaded one.

## Decision

1. **`geology.rock`**, a transient Rgba8Unorm texture on the `vis.depth` pixel grid, written by the pass `geology.rock` (compute, reads only `vis.depth`), before the resolve and the stand:
   - x: e, the rock cover of the pixel's footprint (0 to 1), prefiltered by footprint (ADR 0010): the placement's omitted noise variance turns the step into a footprint mean, and the slope term fades out past 2 to 8 m footprint;
   - y: f, the cell's rock fraction (bilinear between cell centres);
   - z: (lithology id | k code << 4) / 255; lithology ids are `stw_geology::LITHOLOGY`; k = 0.8 + code x 1.2 / 15 (`stw_geology::topo_factor`);
   - w: 1 where the field has data, 0 elsewhere (no rock, every consumer behaves as before).
   The cell mean of e is f for a Gaussian placement score (unit test) and within 0.05 of f on the lidar's own slope distribution (`tools/cov_twin.py`); screen space sees more rock than area on faces turned to the camera, which is correct for steep-first placement.
2. **A_r per lithology as a uniform**: `stw_geology::Geology::end_members` ([[f32; 4]; 9], linear rgb, w 1 where measured). Consumers copy it into their own uniforms. A transient channel would cost bandwidth for a value that is constant per lithology.
3. **The unmixing rule**, the same in every consumer: with rho the pixel's terrain albedo and rho_k = k rho its flat-equivalent,
   - f_eff = min(f, 0.97, the largest f that keeps the rest at 15% of rho_k in every channel), e_eff = e f_eff / f;
   - rock pixels A_r, the rest a_rest = (rho_k - f_eff A_r) / (1 - f_eff);
   - the cell mean is rho_k (rule 4 against the flat-equivalent albedo).
4. **Stand**: weight (1 - e_eff) w / (1 - f_eff) (capped at 1), so trees leave rock pixels and the cell's tree cover moves onto the rest; the stand's slope cutoff goes. The resolve applies this as an interim (`app.slang`) until the stand reads `geology.rock` itself (trees-conifer, same day as acceptance).
5. **Materials** selects its rock material by e and lithology (next geology-0001 step; the material function lives in materials, ADR 0018).
6. **Terrain**: the topographic correction belongs to the albedo pages. Until terrain applies it, geology carries k in the field and the resolve applies it; when terrain's pages are corrected, k becomes 1 and this field drops it (format version bump).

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
