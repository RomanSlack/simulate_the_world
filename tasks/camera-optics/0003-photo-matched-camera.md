---
id: camera-optics-0003
layer: camera-optics
title: Photo-matched camera: EXIF and RAW ingestion, camera spectral matrix, linear comparison
status: open
owner:
branch:
claimed_at:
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
