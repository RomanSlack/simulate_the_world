---
id: camera-optics-0009
layer: camera-optics
title: vv014 far black pixels lighter and bluer than the libRadtran path radiance, find the stage
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [lighting-gi-0010, trees-conifer-0016]
metric: atmosphere path radiance at the pixel vs libRadtran
---

## Goal

rock1 (lighting-gi-0010) found that a black object 3 km away at 9.9 deg elevation in the vv014 view should be Lab 13.8/+1.9/-15.0 (libRadtran DISORT, AOD 0.05, white-balanced to a sun-facing white), the CPU `model::aerial_perspective` gives 12.7/+1.7/-13.4, but the rendered frame's black pixels read 19.9/+4.7/-23.5. Find which stage adds the excess (GPU aerial perspective, exposure, white balance, response curve), with numbers per stage at the pixel. Fix it. Check that the owner view and the Dive do not regress.

Repro: `stw --headless --no-hud --forest --stand 40.656,-111.835,92,11 --eye 10 --fov 16.3 --utc 2008-06-12T00:52 --shots 0 --warm 64`, with `STW_STAND_DEBUG=6` so ground pixels are black before aerial perspective.

## Result (2026-12-11, claude-agent-camera3)

**Nothing after the atmosphere adds radiance. The GPU path radiance matches libRadtran. The difference comes from the comparison: the frame is a camera image (exposure plus response curve), not radiance relative to white.** No engine change was made, so the owner view and the Dive are unchanged.

Tool: `layers/camera-optics/tools/frame_to_radiance.py` inverts the chain from the PNG and `--stats`: DoRF, then the white-balance gains, then exposure 683 / L_sat with L_sat = 1.2 x 2^EV100. Runs: `layers/camera-optics/tools/vv014_stage.sh` on the L40S. Frame: EV100 13.67 (auto), AWB gains 0.898 / 1 / 1.113.

The libRadtran 3 km path radiance (rad32: 0.476 / 0.790 / 1.447 W m^-2 sr^-1), pushed forward through the engine's stages:

| Stage | Lab (read as rock1 reads it) | Change |
|---|---|---|
| 1. Path radiance / sun-facing white (rock1's reference) | 13.8 / +1.9 / -14.9 | |
| 2. Engine AWB instead of sun-facing white | 13.7 / +0.9 / -12.7 | AWB makes it less blue, not more |
| 3. Plus auto exposure: sensor fraction c = 0.019 / 0.035 / 0.070; sun-facing white lands at c = 2.02 (green), +1.0 stop over white = 1 | 21.5 / +1.1 / -16.0 | **L* +7.8** |
| 4. Plus DoRF response, PNG decoded as sRGB | 20.3 / +6.5 / -27.0 | **a* +5.4, b* -11.0** (the DoRF toe is near linear in encoded value; decoding it as sRGB expands shadow contrast and chroma) |
| Frame, black-target pixels (median of the mode-6 navy pixels) | 18.3 to 22.8 / +4.7 to +6.1 / -24 to -26 | matches stage 4 |

Inverted back to radiance, the frame's black-target pixels are 0.95 to 1.24 x libRadtran in R, 0.87 to 1.13 in G and 0.85 to 1.06 in B, depending on the image rows. Without a per-pixel depth these pixels lie at about 3.0 to 3.4 km, judged from the G radiance between the 3 and 5.6 km libRadtran rows. Converted back to white-relative Lab they read 12.5 to 15.1 / +1.4 to +2.0 / -13.6 to -14.2, against 13.8 / +1.9 / -14.9 for libRadtran and 12.7 / +1.7 / -13.4 for the CPU model. The GPU per-pixel transmittance and froxel in-scatter agree with both.

So rock1's 19.9 / +4.7 / -23.5 is mostly stage 3 (L*) and stage 4 (chroma). Both work as designed: the meter places the geometric mean at 10.4% of saturation, and this view is dark forest with no bright rock yet, so the meter puts sun-facing white at 2x saturation. DoRF is the measured median of real camera curves.

## Against the photo (open, not this task's fix)

Same box (mountain band, 30 to 95% across, 55 to 85% down), Lab of linear means read as sRGB:
- Photo vv014: darkest 2% 8.6 / -3.5 / -4.8, median 31.3 / -7.9 / +9.9, sky median 54.8 / +0.4 / -43.3.
- Engine, auto exposure: darkest 2% 14.4 / +1.4 / -15.2, median 38.2 / -24.0 / +11.3, sky 54.6 / +1.3 / -35.2.
- Engine, `--response camera`: darkest 2% 13.5 / +1.4 / -14.0, sky 49.5 / +0.6 / -30.5.

So at equal sky L*, the engine's darkest mountain pixels are lighter and bluer than the photo's. That is real, and physics says a black object at 3 km has 16.5% of the radiance of the sky at 18 deg (libRadtran). Candidates, none measured yet:
1. The D80's tone curve and picture control crush shadows more than DoRF does. The held-out cameras in camera-optics-0003 had p5 L* 10.7 against 12.3 for DoRF, which covers about 2 of the 6 L*.
2. The photo's darkest pixels are nearer than 3 km (the foothill forest), so they carry less path radiance.
3. A polarising filter. The photo's sky is 8 b* bluer than ours. The EXIF exposure, f/5.6, 1/125 s, ISO 100 (EV100 11.94), is 2.7 stops brighter than sunny 16 for a sunlit scene. At that exposure the engine frame blows out (gallery 1013), so the EXIF is not a usable absolute anchor for this photo.
4. Missing bright rock (geology-0001). It would pull the auto exposure down by roughly the 1 stop of stage 3.

Recommendation: compare physics against `color.hdr`, or against frames inverted with `frame_to_radiance.py`, never against PNG values read as sRGB. For the look against the photo, retest the dark-pixel L* after rock exposure lands, because it moves the meter.
