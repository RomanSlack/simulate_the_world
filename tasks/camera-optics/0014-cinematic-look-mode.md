---
id: camera-optics-0014
layer: camera-optics
title: Cinematic look mode (filmic tone curve, optional grade, circular polariser)
status: claimed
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
