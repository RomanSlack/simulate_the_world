---
id: camera-optics-0014
layer: camera-optics
title: Cinematic look mode (filmic tone curve, optional grade, circular polariser)
status: done
owner: agent-camera-optics-0014
branch: camera-optics/0014-cinematic-look
claimed_at: 2026-12-12
depends: []
metric: owner rating of hero renders; no change to scored photo-matched output
---

## Goal

The owner wants a cinematic mode (2026-12-12, docs/goals/wasatch-hero-shot.md). Add a switchable look to camera-optics that can be selected at runtime (`--look cinematic`):

- a filmic tone curve, AgX or similar, with a highlight shoulder and saturation handling;
- an optional restrained grade;
- a physically based **circular polariser** filter. The polariser is also valid for photo matching, since many landscape photos use one. It needs the sky's polarisation from the atmosphere layer: Rayleigh degree and angle against the sun.

## Acceptance criteria

- The default (photo-matched camera) output is byte-identical with the look off.
- The cinematic look is exposed as an option and documented. It is never used in any score against photos.
- Polariser: sky darkening against the angle from the sun follows the Rayleigh polarisation (maximum at 90 degrees). Validated against a measured or reference sky polarisation map.
- Cost under 0.1 ms at 1080p on the 4070 SUPER.
- Gallery: owner view and vv014 with the look off and on. Captions say which.

## Notes

- Inspired by felixpy/vitrine (MIT; AgX tone mapping after linear HDR, display-space dither).
- Dither: add a TPDF plus or minus 1 LSB display dither in both modes if banding shows in the sky.

## Result (2026-12-12, agent-camera-optics-0014)

- Look and dither done: `--look agx|cinematic` (`CameraObserver::look`). Look off is byte-identical (observer hashes 8/8 on llvmpipe). Cost +0.005 ms at 1080p on the L40S; the 4070 SUPER was not measured because the local GPU is down. Gallery 1200 to 1202 (owner view 15:00 and 20:30 MDT, vv014; look off vs on).
- The dither is on in the look only. Adding it to the default would break byte identity, and sensor noise already dithers the default.
- Circular polariser: **not done.** It needs atmosphere to publish polarised radiance (rule 6), proposed as ADR 0032. Its acceptance criterion stays open: a follow-up task once the ADR is accepted.

## Follow-up 0014-2 (2026-12-12, branch camera-optics/0014-cinematic-look-2)

- Grey cumulus fixed by a highlight shoulder after AgX: cloud p95 L* within 2.5 of look-off on the owner view at 15:00 and 20:30 and on vv014, shadows unchanged, 20:30 richness kept. Gallery 1210 to 1213.
- `--look-wb A` (partial white-balance adaptation in the look); default stays full scene WB (numbers in the layer log).
- Open: does real camera AWB neutralise golden hour? Needs golden-hour reference photos with EXIF white balance.

