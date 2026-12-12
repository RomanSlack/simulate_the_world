---
id: camera-optics-0011
layer: camera-optics
title: Auto white balance vs what real cameras applied (vv014, vv003, vv010, vv002)
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [camera-optics-0010, atmosphere-0014]
metric: implied camera WB gains vs engine AWB gains; vv014 vegetation b/r vs photo
---

## Goal

forest1 found that at vv014 the engine AWB gains (0.898 / 1 / 1.112) multiply b/r by 1.24. Engine vegetation b/r is 0.76 before AWB, which matches the photo's 0.75, and 0.96 after it. Lead's hypothesis: our AWB is grey-world-like and pushes warm frames blue, which real cameras (illuminant estimation clamped toward daylight) do not do. Tasks:
- Check what our AWB does.
- Measure the gains real cameras applied in vv014, vv003, vv010 and vv002, and compare them with ours.
- Fix the AWB model if it is wrong.

Gates: grey card neutral within 2% under the sun; vv014 green b/r within 0.05 of the photo; the Dive and orbit_shots_check unchanged in space.

## Result (2026-12-11, claude-agent-camera3)

**Our AWB is not grey-world, and the cameras did not apply less correction than ours. No AWB change. The vv014 green gap is the vegetation, not the white balance.** The two gates conflict: undoing the AWB would meet the green gate (0.75 vs 0.79) but break the grey-card gate by 24%. Tool: `layers/camera-optics/tools/awb_check.py`; output `$STW_DATA/derived/camera-optics/sky_color_lrt/awb_check.json`.

1. **What our AWB does** (`apps/stw/src/engine.rs`, atmosphere-0014). It uses the illuminant, not the frame: the gains neutralise a level grey card lit by the sun (transmitted irradiance x cos) plus the SH9 sky irradiance, with green fixed at 1. Frame content never enters. Against libRadtran's global horizontal irradiance at each view, the engine gains match within 1.2%, so the grey-card gate (2%) already holds:

| View | Engine R / B gains | libRadtran full neutralisation |
|---|---|---|
| vv003 | 0.905 / 1.066 | 0.899 / 1.067 |
| vv010 | 0.904 / 1.074 | 0.898 / 1.072 |
| vv002 | 0.902 / 1.087 | 0.895 / 1.083 |
| vv014 | 0.898 / 1.112 | 0.889 / 1.099 |

2. **Gains the cameras applied, from the sky.** The sky's colour under D65 is physics (libRadtran; the day's AOD gives one bound, Rayleigh only gives the bluest possible), and the photo shows camera gain x sky. So the implied camera B gain lies between photo B/G / Rayleigh B/G and photo B/G / day-AOD B/G:

| View | Camera | Implied B gain | Engine B gain | Verdict |
|---|---|---|---|---|
| vv003 | H300 | 1.03 to 1.20 | 1.066 | consistent |
| vv010 | H300 | 1.01 to 1.42 | 1.074 | consistent, or the camera is bluer |
| vv014 | D80 | 1.17 to 1.29 | 1.112 | the camera applied at least our blue gain |
| vv002 | H2 | 0.79 to 1.03 | 1.087 | this camera stayed warmer |

   vv014's implied R gain is 0.58 to 0.65, far below any white balance (ours 0.898): the D80 rendered that sky cooler and more saturated than physics (colour rendering, or a polariser), which is the opposite of keeping warmth.

3. **Neutral surfaces.** vv003's concrete and bare ground read R/G 1.00, B/G 0.95 (b* +2.2) in DoRF-linear terms, and vv010's read 1.10 / 0.94 (b* +3.8). Concrete is slightly warm under neutral light, so the H300 neutralised the light at least as fully as our AWB. Uncorrected, these would read about b* +10.

4. **Vegetation b/r is a scene property, not a white-balance probe.**

| View | Photo | Engine, after AWB | Engine, before AWB |
|---|---|---|---|
| vv003 | 0.87 | 0.55 | 0.47 |
| vv010 | 0.43 | 0.59 | 0.50 |
| vv002 | 0.62 | 0.54 | 0.45 |
| vv014 | 0.79 | 0.93 | 0.75 |

   The engine is off in both directions, by up to 40%. At vv014, the before-AWB match is a coincidence of two errors cancelling: warm, uncorrected light on vegetation that is too blue-green.

   What the photo shows on Olympus is Gambel oak, maple and grass: yellow-green, and lit by sun with green interreflection in the shade. The engine shows conifer crowns, whose sky-lit shade reads b* -14 against the photo's +3 (camera-optics-0010). The fix belongs to trees-conifer, ecology and lighting-gi (canopy spectra and shade interreflection), not to the camera.

5. **Later, not for vv014.** Real cameras do keep some warmth in very low sun (golden hour, sun below about 10 deg). That would be a separate clamp for the Dive's sunset, measured on low-sun pairs. Here vv014 at 21 deg shows no partial correction, so adding a clamp now would move the engine away from this photo.

Gates: grey card is neutral within 1.2% of libRadtran (passes). vv014 green b/r is 0.93 vs 0.79 (fails, and cannot be met by the camera without breaking the grey card). The Dive and orbit_shots_check are unchanged, since no code changed.
