---
id: atmosphere-0014
layer: atmosphere
title: "Valley View sky round 2: hue, brightness and the measured aerosol phase function"
status: review
owner: claude-agent-sky8
branch: atmosphere/0014-valley-view-sky-2
claimed_at: 2026-12-11
depends: [atmosphere-0013]
metric: sky dE2000 p95 vs libRadtran clean sky (3.40 after 0013); sky dE vs clean-day photos (10.6); L* offset vs photos (about -7)
---

## Goal

Continue the sky climb from atmosphere-0013 (see its task file and the README log) at the owner's Valley View camera (docs/goals/valley-view.md): clean natural air, no pollution.

Open items from 0013, in the order to try:
1. Sky hue 5 to 9 deg more violet than libRadtran (three-wavelength rendering). Find the physically right fix (more spectral samples or a proper spectral-to-RGB integration) rather than a fitted 3x3 matrix; ADR if the colour contract changes.
2. Renders about 7 L* darker than clean-day photos: camera colour processing beyond the tone curve (camera-optics: white balance, colour matrix, phone-style processing).
3. ONAQ's measured aerosol phase function (1.2 to 1.4x more scattering at 60 to 180 deg than the current model).
4. A larger clean-day photo set near heading 156 (0013 had 5). Wikimedia asks automated clients for a User-Agent with contact details: use a generic project client name and no personal email; if blocked, fetch slowly via the category API thumbnails that worked for bench/judges/fetch_refs.py.

## Acceptance

Each item measured before/after (metrics above), logged in experiments.jsonl, gallery before/after at the owner's camera; Dive default unchanged unless an ADR says otherwise.

## Results (2026-12-11, claude-agent-sky8)

Owner camera `apps/stw --headless --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --warm 48`, L40S. Every attempt in `layers/atmosphere/experiments.jsonl` (and one in camera-optics'); gallery 940 to 943. Display boxes re-made (0013's box file was not kept): render top [0.3,0.02,0.7,0.12], above ridge [0.45,0.33,0.55,0.38]; clean photo set = vv003 and vv010, the only photos clean in both AERONET ONAQ (0.039) and MERRA-2 over SLC (0.06).

| Metric | Before (main) | Band scattering | + auto white balance |
|---|---|---|---|
| sky dE2000 p95 vs libRadtran clean sky (aod050) | 3.40 | 2.79 | (camera only) |
| sky dE2000 median, same | 1.75 | 0.44 | |
| mean hue offset vs libRadtran (deg) | +5.25 | -0.29 | |
| dome hue offset, sun -4 / 2 / 5 / 15 / 30 / 60 (AOD 0.082) | 11.4 / 8.3 / 6.3 / 6.2 / 6.0 / 5.5 | 3.0 / 0.0 / 0.3 / -0.1 / -1.1 / -1.2 | |
| display sky dE vs clean photos vv003+vv010 (mean of 2 boxes) | 9.47 | 7.67 | 7.33 |
| same vs 0013's set vv002+vv003 (0013's photo Lab means) | 8.79 | 6.74 | |
| top fifth of frame, CIELAB (lead's check): a*, hue | +4.8, 280.1 | +2.4, 274.9 | +2.4, 274.5 (photos +0.9 to +4.0, 271 to 276) |
| ridge contrast (display, linearised) | -0.332 | -0.328 | -0.324 (clean photos -0.315, -0.451) |

1. **Hue (done, physical).** Cause: the channel wavelengths match the direct beam; scattered light is weighted by beta(lambda) and the Rec.709 red CMF is negative 465 to 550 nm, so the red channel scattered 13% too much (the magenta). Fix: band-averaged scattering coefficients, extinction unchanged (ADR 0022 Proposed, `tools/reference/scattering_band.py`), shipped in the Valley View preset only; Dive unchanged (orbit stills main vs branch max 1 to 2 codes, the same as main vs main run to run: 1 code, mean 0.19).
2. **Brightness (measured, not fitted).** New photo-matched method (`--exif N,T,ISO`, engine at the photo's place, time, heading, fov, exposure): vs vv003 the hue matches within 1 deg top to ridge; the photo is 1.18 to 1.34x brighter and 27% more chromatic at equal exposure on a clean day. More aerosol would brighten but whiten, so this is the camera's JPEG rendering (REI-style brightness, saturation), camera-optics-0003. 0013's 7 L* compared boxes at different sky geometry. Auto white balance to the light at the camera (5,835 K) shipped in the profile (`--wb scene`): chroma +3.7.
3. **ONAQ phase (measured, not shipped).** Clean summer days (250, AOD550 <= 0.06): 1.21x OPAC at 90 deg, 0.78x at 20 deg; changes the viewed sky by 1 to 6% (median dE 1.1). Needs a libRadtran run with `aerosol_file moments` before replacing OPAC.
4. **More photos (negative).** Commons geosearch, 1,300 geotagged valley files: 1 passes the clean-summer screen and none is a sky view. Owner phone photos requested (`docs/needs-you.json`).

**"No pollution" vs the clean-day photos:** keep the clean air; do not add haze to match photos. With photos clean by both records the render's ridge contrast (-0.33) sits inside the photos' (-0.32, -0.45); 0013's -0.267 average included vv002 from a day with valley AOD 0.10. The physical difference between natural (0.05) and today's typical summer valley air (0.10 to 0.14) is about 0.04 to 0.06 in contrast at Lone Peak (0013: -0.281 at 0.05, -0.245 at 0.082), smaller than the box-to-box spread of the photo metric (about 0.07).

Unproven: libRadtran with the ONAQ phase; band factors at twilight beyond the -4 deg MYSTIC dome (p95 6.66 to 7.00); RTX 4070 SUPER timing (two multiplies per medium sample, not timed); camera JPEG rendering on more than one camera.

