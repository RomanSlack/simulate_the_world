---
id: camera-optics-0012
layer: camera-optics
title: vv014 shade too light and blue, too much path in-scatter or a camera black point?
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-12
depends: [trees-conifer-0021, camera-optics-0009]
metric: darkest-shade / reference radiance ratio, engine vs libRadtran vs photo
---

## Goal

forest1 (trees-conifer-0021) found that at vv014 aerial path radiance supplies 79% of the blue in the shade. The engine's darkest pixels are L* 12, b* -16, close to path alone at L* 10, b* -17. The photo's darkest 1% are L* 4.8 and neutral.

Test with exposure-independent ratios (darkest shade over a reference radiance) in the engine, in libRadtran (slant path to the face, the day's AOD, black target) and in the photo (DoRF-linear). Then decide between an atmosphere fix and a camera black-point or flare model. If the camera has a black-point offset, check other photos (vv003, vv010 shadows) before changing anything.

## Result (2026-12-12, claude-agent-camera3)

**Neither an atmosphere fix nor a camera black point. Our path radiance matches libRadtran for the AOD we give it, and the camera has no black offset. The photo's shade sits at or below the darkest path any sunlit atmosphere can give at that distance, so what remains is the day (nearly aerosol-free), the lens (vignetting at the frame edge), and possibly a polariser. No code change.**

### Geometry

`tools/vv014_depth.py` ray-marches the 3DEP 1/3 arc-second DEM at the solved pose (roll included). Its skyline agrees with the photo's sky mask on 98.3% of sampled pixels. The photo's darkest 1% are in the shaded north slope (right third of the frame):
- distance 2.34 to 2.79 km (median 2.55);
- view elevation 10.7 deg, azimuth about 154 deg.

`tools/vv014_path_shadow.py` finds 0% of the view path in terrain shadow. Only 5% of the target surfaces are in cast shadow: the slope is self-shaded (facing away from the sun at 21 deg), and the air in front of it is sunlit.

### Exposure-independent ratio: darkest 1% / sky at 18 to 22 deg, same columns, G channel

`tools/vv014_shade_box.py` and `tools/vv014_path_ratio.py`.

| Source | Ratio |
|---|---|
| Photo (DoRF-linear) | **0.087** (0.072 against the centre sky, which reads brighter because of lens vignetting) |
| libRadtran path alone (black target), Rayleigh only | 0.108 at 2.55 km (0.097 to 0.118 over 2.3 to 2.8 km) |
| libRadtran, AOD 0.03 | 0.141 |
| libRadtran, AOD 0.05 | 0.159 |
| libRadtran, AOD 0.068 (ONAQ June median; 2008 has no AERONET data) | 0.175 |
| Engine, AOD 0.05 (the `--stand` default) | 0.156 |
| Engine, AOD 0.02 | 0.137 |
| Engine, AOD 0.01 | 0.129 |

- **The engine's aerial perspective is right.** At the same AOD it matches libRadtran's path alone (0.156 vs 0.159), and the engine's dark pixels also carry a little shade radiance on top. Halving the in-scatter would break that agreement.
- **The photo is below the Rayleigh-only floor.** A black target behind 2.55 km of sunlit, aerosol-free air reads 0.108 of the sky; the photo reads 0.087. Within this measurement, only these close the gap:
  - lens vignetting: the dark pixels sit 970 px from the image centre, the same-column sky 776 px. A kit zoom wide open at 55 mm f/5.6 loses a fair fraction of light there, and photo-matched `--stand` renders have no vignetting.
  - a nearly aerosol-free day (AOD 0.02 or less);
  - possibly a polariser.

### Camera black point or flare subtraction: none found

- **No black clipping in any photo.** Pixels with all channels at 4/255 or below: 0.0035% in vv014, 0% in vv003, 0.0097% in vv010, 0% in vv002, 0.0001% in vv007. There is no pile-up at 0, which a black-point offset would produce. vv003 and vv010 were checked as asked.
- **The D80's own curve.** A Nikon D80 raw from raw.pixls.us with its embedded JPEG (`tools/rpu_model.py`, `tools/cam_toe.py`) maps the photo's dark and sky JPEG values back to a scene ratio of 0.071. DoRF gives 0.072. So the D80 toe equals DoRF here.
- **The population.** Across 80 daylight camera scenes, each scene's own curve gives a median of 0.065, p95 0.117, maximum 0.16. Nikon DSLRs of that era (D40 to D90, 7 scenes) give 0.025 to 0.117.

### What cameras do in deep shadow (population, not tuned here)

`tools/dark_chroma.py`. JPEG chroma relative to DoRF falls in the darks:
- cameras (93 scenes): 0.61 at L* 2 to 8 (p25 0.40), against 0.85 at L* 40 to 70;
- phones: 0.52 against 1.00.

The darkening is small: median -0.8 to -1.8 L* in the darks. This shadow desaturation (chroma noise reduction) is real and the engine lacks it. It covers part of the photo's neutral darks (b* -2.5) against our blue ones (b* -17), but not most: at L* 8 to 11 the relative factor is only 0.72 to 0.92. It is proposed as a separate measured camera feature, not done here.

### Decision and hand-offs

- **Atmosphere:** no model change.
- **vv014 view (lead, valley-view):** the photo is consistent only with a very clean day. Run the vv014 view at `--aod 0.02` (shade ratio 0.137, darkest L* 7.9), and keep 0.05 as the default where there is no data.
- **Camera (new task to open if wanted):**
  - shadow desaturation from the population curve above, applied as relative chroma vs output L* so midtones are untouched;
  - lens vignetting on for photo-matched views when the lens is known.
- **trees-conifer, lighting-gi:** the shade's own radiance still matters for the box's p25 (photo L* 10.6, b* -2.7; engine 14.0, b* -11 at AOD 0.02).
