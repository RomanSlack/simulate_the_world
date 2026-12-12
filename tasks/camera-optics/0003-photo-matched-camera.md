---
id: camera-optics-0003
layer: camera-optics
title: Photo-matched camera: EXIF and RAW ingestion, camera spectral matrix, linear comparison
status: review
owner: claude-agent-camera3
branch: camera-optics/0003-photo-matched-camera
claimed_at: 2026-12-11
depends: [camera-optics-0002, bench-0002]
metric: optics.photo_luminance_err
---

## Goal

Make the camera observer reproduce a specific reference photograph's camera: exposure from EXIF (N, t, ISO), white balance, sensor colour matrix, vignetting and lens blur from the lens profile, and compare in **linear RAW space** (DNG) so the manufacturer's JPEG curve never enters the comparison.

## Context

- README "What reality looks like: the camera"; research 04 point 3 ("camera model matching").
- Sensor sensitivities: Jiang, Liu, Gu and Susstrunk 2013 (28 cameras). Derive a 3x3 Rec.709-to-camera matrix per camera and measure its error against a spectral render (Mitsuba 3) of a colour chart with measured reflectances.
- When only a JPEG exists, invert the response with the EMoR basis (Grossberg and Nayar) and report that the result is lower confidence.

## Acceptance criteria

- `optics.photo_luminance_err` reported on at least 5 clear-sky photo-matched views (sky patches first, since `atmosphere` is the most mature scene layer): median absolute log2 error after EXIF exposure.
- Matrix error (mean Delta E00 on 24 chart patches, RGB pipeline vs spectral) recorded per camera model.
- No reference photo or RAW file in the repo (`bench/references/`, held-out rules).

## Lead note 2026-12-11 (Valley View priority)

Owner: "you see how different the grass color is right and the luminosity of the scene too". Measured (CIELAB, whole frame): engine L mean 44.9 to 54.2, p5 to p95 31 to 58 (v7 grass) vs real field photos L mean 56 to 60, p5 to p95 31 to 83. Ground chroma 12 to 20 vs 25 to 28. atmosphere-0014 found the photo sky 1.18 to 1.34x brighter and 27% more saturated at the same exposure (photo vv003, `--exif`), and attributed it to the camera's JPEG processing. First deliverable: a measured consumer-camera / phone rendering profile (exposure, tone curve, saturation, white balance) for the Valley View, fitted from RAW+JPEG pairs or published camera-pipeline data, not to our own renders.

## Result 2026-12-11 (claude-agent-camera3, Valley View camera profile)

Measured consumer rendering profiles from RAW+JPEG pairs:
- HDR+ phones: 82 daylight scenes.
- raw.pixls.us cameras: 69 daylight scenes.

Each was validated on held-out scenes, and photo-matched at EXIF exposure against vv003, vv010 and vv002. Real devices are not brighter than the engine's DoRF camera at a matched meter (phones L* 42, cameras 47, DoRF 51), and DoRF already matches the phone JPEGs' L* contrast. DoRF stays the default. `--response phone` and `--response camera` are available as flags. Full numbers are in the README log and experiments.jsonl; gallery 1010 to 1012; ADR 0023 (Proposed, AWB everywhere).

Not done from the original acceptance list:
- DNG linear comparison of reference photos (none of the photos has a raw file).
- Matrix error per camera vs spectral render.
- `optics.photo_luminance_err` on 5 views: 3 views measured, 2 of them with approximate geometry.
