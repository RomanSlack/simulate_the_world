---
id: camera-optics-0013
layer: camera-optics
title: Camera deep-shadow chroma reduction (default) and measured lens vignetting for photo-matched views
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-12
depends: [camera-optics-0012]
metric: vv014 dark-shade b* and dark/sky ratio; midtone chroma unchanged; Dive unchanged
---

## Goal

Two measured camera traits from camera-optics-0012:
- (a) deep-shadow chroma reduction from the camera population, applied after AWB, on by default, midtones untouched;
- (b) lens vignetting from measured data for photo-matched views with a known lens, off for the default `--stand`.

Gates: grey card unchanged; midtone chroma within 2%; the Dive and orbit_shots_check unchanged beyond the shadow change; vv014 dark-shade b* and the ratio reported before and after.

## Result (2026-12-12, claude-agent-camera3)

### (a) Deep-shadow chroma

Implemented in `optics.slang` `finish` for every camera response (stand-in, DoRF, measured curves). It runs after AWB and the tone curve, on linear display values: chroma around luminance is scaled by `pass.rs` `SHADOW_CHROMA`.

- Knots (display L*, factor): (5, 0.72), (11.5, 0.92), (20, 0.94), (40, 1). Below L* 2 the factor is 1 (`SHADOW_CHROMA_MIN_L`): the population has no data there, so nothing is extrapolated, and space stays unchanged (lead decision, 2026-12-12).
- Source: the camera population medians of JPEG / DoRF C* (0.61, 0.78, 0.80, 0.80, 0.85 at L* 2-8, 8-15, 15-25, 25-40, 40-70; 93 daylight raw.pixls.us scenes, `tools/dark_chroma.py`), divided by the midtone 0.85 so midtones are untouched.
- Why not the absolute 0.61: it includes the population's overall 0.85 chroma, which the engine's DoRF does not have.
- `--no-shadow-chroma` turns it off. Unit test: factor 1 from L* 40 up, monotonic.

### (b) Lens vignetting

`--lens-vignetting K1,K2,K3` uses the lensfun `pa` model, relative illumination 1 + k1 r^2 + k2 r^4 + k3 r^6, with r = 1 at the image half-diagonal. That is lensfun's Hugin normalisation (`libs/lensfun/mod-color.cpp` rescales the stored terms from the half-diagonal of the calibration sensor). It replaces cos^4 when set; off by default.

For vv014:
- EXIF: Nikon D80, 55 mm, f/5.6, MaxApertureValue f/5.7. That fits an AF-S DX 18-55mm f/3.5-5.6 wide open.
- lensfun has vignetting data only for the VR version: 55 mm f/5.6 gives k1 -0.8226, k2 0.6387, k3 -0.2484, which is 0.57 (-0.8 EV) in the corner.
- The non-VR ED II (also a D80 kit lens) has no data. The lens is assumed, not known.

### Gates

L40S runs, `tools/cam13_shots.sh` and `tools/cam13_gates.py`.

- **Grey card:** AWB gains are identical with and without the shadow chroma (vv014, vv003, owner view).
- **Midtone chroma (L* 40-70), on/off:** vv014 0.9997, vv003 1.000, owner 0.9974. Passes (within 2%).
- **Shadow change (mean C* ratio):**

| View | L* < 8 | L* 8-15 | L* 15-40 |
|---|---|---|---|
| vv014 | 0.82 | 0.92 | 0.97 |
| owner view | 0.78 | 0.91 | 1.00 |

- **Dive (frames 0 to 3600, 960x540):** orbit_shots_check passes on every frame. Mean absolute code change is 0.05 to 0.21 and the largest is 4 codes.
- **Space.** First version: 12% of space pixels changed by 1 code (the read-noise grain lost chroma like any deep shadow; mean space code 0.54 to 0.43, frame 0). Lead decision: hold the factor at 1 below L* 2. Rerun with that (L40S, `$STW_DATA/derived/camera-optics/cam13_l2`): **space pixels bit-identical on every Dive frame (0 changed)**, orbit_shots_check ok on all 6 frames, mean |code| 0.01 to 0.30, max 4. AWB identical; midtone C* on/off vv014 1.003, vv003 1.000, owner 0.998; L* < 8 C* vv014 0.81, owner 0.76.
- **Unit tests and lint:** `cargo test -p stw-camera-optics`: 15 unit tests pass. The 3 GPU tests in `tests/gpu.rs` fail on the pod: they cannot create the llvmpipe software device. **Pod environment issue, confirmed on main:** the same 3 tests fail identically on main at the merge base (d4c06c8, `git archive` on the pod, 3 runs: "no Software adapter" twice, one SIGSEGV during adapter probing); they need a software Vulkan driver the pod lacks. Clippy is clean (`-D warnings`) on stw-camera-optics and stw-app.

### vv014 before and after (at `--aod 0.02`, the scoring setting)

Darkest 1% of the shaded north slope over the same-column sky at 20 deg; Lab of those pixels; the slope's darker quarter (p25).

| Setting | Dark/sky ratio | Darkest Lab | p25 Lab |
|---|---|---|---|
| Before (no shadow chroma, no lens) | 0.137 | 7.9 / +4.8 / -16.8 | 14.0 / +0.4 / -11.3 |
| Shadow chroma (new default) | 0.138 | 7.9 / +3.9 / -14.3 | 14.0 / +0.3 / -10.4 |
| Same, held at 1 below L* 2 (final) | 0.140 | 7.9 / +3.9 / -14.2 | 14.0 / +0.2 / -10.3 |
| Shadow chroma and 18-55 VR vignetting | 0.122 | 4.5 / +1.4 / -7.8 | 10.2 / +0.1 / -8.1 |
| Same, held at 1 below L* 2 (final) | 0.122 | 4.5 / +1.4 / -7.8 | 10.1 / +0.1 / -8.1 |
| Photo | 0.087 | 3.5 / -1.5 / -2.5 | 10.6 / -3.6 / -2.7 |

With both traits, darkest b* goes from -16.8 to -7.8 (photo -2.5) and the p25 L* matches the photo (10.2 vs 10.6). What remains is blue in the shade's own light (trees-conifer, lighting-gi) and a ratio still 40% above the photo's. Gallery 2026-12-12 `1060`.
