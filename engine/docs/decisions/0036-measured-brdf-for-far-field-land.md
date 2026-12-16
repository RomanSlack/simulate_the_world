# ADR 0036: Measured directional reflectance (MODIS BRDF shape) for far-field land

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** `terrain` (albedo pages, terrain shading), `trees-conifer` (stand shader), `shrubs` (L3 thicket material), `materials` (ADR 0018 far-field lobe), `data-pipeline`, bench photo scoring (ADR 0035)

## Context

The terrain renders land as Lambertian with the albedo pages (terrain-0011, -0017, -0022, -0033). Those pages are MODIS NBAR-calibrated: nadir view, sun at local solar noon (zenith about 17 to 18 deg at 40.6 N in late June). Vegetated slopes are not Lambertian. Canopies hide their own shadows when the sun is behind the viewer (the hotspot) and show them when lit from the side.

The Valley View sees the Wasatch front at grazing angles. On the 1,500 to 2,500 m slopes, the local view zenith (from the 1/3 arc-second DEM at 90 m) has a median of 72 to 76 deg, with a 90th percentile of 84 to 85 deg (`pipeline/studies/season_brdf_check.py`, journal 2026-12-12).

The directional factor R(local sun, local view) / R(noon sun, nadir) depends on the view:

| View | Sun | Generic vegetation shapes (not measured), median factor |
|---|---|---|
| Owner view (2012-06-25 21:00 UTC) | zenith 26, azimuth 235, side-lit | 0.60 to 0.85 |
| vv009 | zenith 22, azimuth 222, side-lit | 0.58 to 0.85 |
| vv001 | zenith 51, azimuth 268, sun behind the viewer | 1.05 to 1.20 |

The generic shapes are MODIS Ross-Thick/Li-Sparse with f_vol/f_iso 0.3 to 0.9 and f_geo/f_iso 0.1 to 0.25. Even the mildest shape is about ten times the albedo contrast fix of terrain-0033 (1 to 3 DN at the owner view). It is also larger than the June to July dryness step (about +5% r/g, 6 to 12% darker G). Denser canopies have larger volume and geometric terms, so the side-lit darkening is stronger on thickets than on open grass. That is the "dark patches on tan" the photos show and our renders do not.

NEON REDB's own FlexBRDF fit cannot stand in for the shape. It was fitted within about 17 deg of nadir and gives 1.3 to 6.6 at these grazing angles. MODIS MCD43A1 (v6.1, 500 m, daily, 16-day window) has per-pixel kernel weights (f_iso, f_vol, f_geo) per band, fitted over view zenith up to about 65 deg. The Planetary Computer does not host it; LP DAAC needs an Earthdata login (needs-you item `earthdata-login`).

## Decision

1. **Reference frame (rule 4).** The albedo pages stay what they are: reflectance at nadir view and the local-noon sun of the season window (NBAR). A second pair of page sets holds the BRDF shape on the same cube-sphere grid and pyramid, per band: the volumetric and geometric weights premultiplied by the page albedo and normalised so that the shape at the reference geometry is 1.
   - Stored values: V = A x f_vol / R_ref and G = A x f_geo / R_ref, where R_ref = f_iso + f_vol K_vol(noon, 0) + f_geo K_geo(noon, 0).
   - Shaded reflectance: R(view) = A + V (K_vol(view) - K_vol,ref) + G (K_geo(view) - K_geo,ref).
   - This is linear in (A, V, G), so a coarser cell's area mean of its children's (A, V, G) is exactly the mean of their reflectances at any geometry. Rule 4 holds at every view, not only at the reference.
   - At the reference geometry R = A, so every existing metric and the level-14 MODIS forcing are unchanged.
2. **Data.** MCD43A1 v6.1 for tile h09v04 (and h09v05 for the south of the AOI), median of 2019 to 2023 over the season window of the albedo set (June: days 161 to 185; July: 182 to 204, terrain-0035).
   - Use only BRDF_Albedo_Band_Mandatory_Quality = 0 (full inversion).
   - The 500 m shape is carried to the 33 m cells unchanged in a first step. Step 2 (below) may modulate it by lidar cover.
3. **Fallback when MCD43 is missing or poor.** Magnitude inversions (quality 1), fill, or fewer than 3 full-inversion dates in the window take, in order:
   - (a) the median shape of full-inversion pixels of the same LANDFIRE BpS community within the AOI;
   - (b) the median shape of all natural full-inversion pixels;
   - (c) Lambertian (V = G = 0).

   The source is recorded per cell (column `brdf_source`). Water and snow are always Lambertian here; snow-ice owns snow BRDF.
4. **One shape for near and far.** The stand shader (trees-conifer, from 600 m out) and the shrubs L3 thicket material compute their own directional behaviour from structure: crown self-shadow and the phase tables.
   - They do not apply the terrain ratio on top. That would count the shadowing twice.
   - The MCD43 shape becomes their calibration target instead: the cell-mean directional factor of each shader, over the bench geometries (owner view, vv001, vv009, vv014, west stand), must match the cell's MCD43 factor within 5%.
   - Where a shader fades out to bare terrain (the stand's far limit, L3's footprint threshold), the terrain applies the ratio. At the handover the two agree by construction of that target, so there is no seam.
   - Pixels no shader covers (open grass, soil, scree) use the terrain ratio directly.
5. **Grazing angles.** MODIS kernels are fitted up to about 65 deg view zenith; the valley looks at 72 to 76 (median) and up to 85. The Li-Sparse secant terms diverge toward grazing.
   - The terrain evaluates the kernels at min(local view zenith, 70 deg) and min(local sun zenith, 75 deg).
   - The ratio's departure from 1 beyond those limits is then faded linearly to 0 at 89 deg. Grazing samples are also footprint-averaged by the terrain's prefiltering, so there is nothing to amplify.
   - The limits are parameters, validated below. They are not physics.
6. **Validation before default.** vv001 (sun behind the viewer, the hotspot, predicted brighter) and the owner view and vv009 (side-lit, predicted darker) bracket the effect. With photo-day conditions (ADR 0035) and forest1's photo score (vv001, vv009), the term must:
   - (a) move the mid-slope luminance ratio between the hotspot and the side-lit views toward the photos' ratio;
   - (b) raise open-to-thicket patch contrast on side-lit views toward the photos;
   - (c) not regress vv014 or the orbit checks.

   It stays behind a flag (`--brdf`) until (a) to (c) pass.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A hand-made shadow factor per community | Not measured; no constraint on how it varies with geometry; violates "climb with numbers". |
| NEON FlexBRDF weights (already on the pod) | Fitted within about 17 deg of nadir; extrapolates to 1.3 to 6.6 at the valley's angles. Keep it as a near-nadir sanity check only. |
| Generic archetype shapes (Jiao et al. 2014) everywhere | Usable as fallback (c'), but the factor spans 0.60 to 0.85 across plausible shapes at the owner view, which is the whole effect. Measured per pixel is needed. |
| Apply the ratio in every shader as well as terrain | Double counts self-shadowing in the stand and L3 shaders; near and far would disagree. |
| Bake per-view directional albedo | Breaks for a moving camera and sun; the kernel form is cheap enough to evaluate live. |

## Consequences

- **Cost:**
  - Shading: one extra fetch per terrain pixel (V and G as two RGBA16F atlas tiles, or one RGBA32 per pixel). Both kernels need about 60 ALU ops: 2 arccos, 3 tan or sec, 1 sqrt.
  - At 1920x1080 with about 2 M terrain pixels: about 0.03 to 0.05 ms on the L40S, about 0.05 to 0.08 ms on the 4070. This is to be measured with the exclusive lock before it is accepted into the terrain budget slice.
  - Memory: two more page sets the size of the albedo (A18 33 MB on disk at u16x4; GPU atlas about 2x the albedo atlas at 16-bit).
- **Pipeline:** a data-pipeline task to fetch MCD43A1 and build the shape pages beside the albedo (same pyramid code, premultiplied means). It needs the Earthdata login.
- **Shaders:** trees-conifer and shrubs gain a calibration test against the MCD43 factor. Their phase tables become measurable instead of free parameters.
- **Rule 4:** exact under premultiplied means (decision 1). The bench adds a check that a parent's (A, V, G) equals the area mean of its children within 1%.
- **Step 2 (later, separate ADR if needed):** split the 500 m shape into open and thicket shapes using lidar cover (data-pipeline-0015), by regressing full-inversion pixels' weights on their cover share. Thickets would then darken more than grass inside one 500 m pixel.

## How we would know we were wrong

- With photo-day conditions, the hotspot and side-lit photos (vv001 against the owner view and vv009) show a mid-slope luminance ratio the term does not move toward, or moves past by more than its own uncertainty.
- Patch contrast on side-lit views does not rise, or forest1's score regresses.
- The fitted grazing limits (decision 5) need to be pushed to the point where the ratio no longer depends on MCD43 at all. That would mean the valley's geometry is outside what MODIS constrains, and the next step is a canopy radiative-transfer model (for example a geometric-optical model fed by lidar structure) instead.
