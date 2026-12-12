# 2026-12-12

- `967-terrain-0023-spin-residency.png`: terrain-0023, live engine offscreen replay of `spin.txt` on the L40S (pages v4 warm, `--no-near-shadows`): terrain residency CPU ms and near-eye missing per frame, terrain-0021 (red, evicting 16k to 19k at once) vs terrain-0023 (blue, eviction spread over frames).
- `1060-camera-optics-0013-vv014-shadow-chroma-vignetting.jpg`: camera-optics-0013, live engine (`stw --stand` at vv014's solved pose, `--aod 0.02`, L40S). Panels: before; with the cameras' deep-shadow chroma reduction (new default); plus the measured 18-55 VR vignetting at 55 mm f/5.6 (lensfun); the photo (reference, not the engine). Darkest shade b* -16.8, -14.3, -7.8; photo -2.5.
