# ADR 0023: Camera auto white balance in every view

**Status:** Proposed
**Date:** 2026-12-11
**Affects:** `camera-optics` (camera observer white balance), `apps/stw` (default of `--wb`), every layer whose output is judged in display colour (the Dive golden stills, terrain and materials colour checks)

## Context

The camera observer multiplies scene RGB by white-balance gains before its response curve (`CameraObserver::white_balance`). atmosphere-0014 added auto white balance (`--wb scene`): gains that make the light on a level grey card at the camera (the sun's irradiance times the cosine of its zenith angle, plus the SH9 sky irradiance) neutral, green 1. It is on only in the Valley View profile (`--stand`). With camera-optics-0003 it is also on for photo-matched views (`--exif` without `--stand`). Every other view, the Dive included, uses D65 gains [1, 1, 1].

terrain-0017 (2026-12-11) measured warm ground at the Mount Olympus evening view (g/r 0.80 at sun 21 deg) and at the Valley View (g/r 0.89 at sun 60 deg), with `--no-albedo`, and read the gains as [1, 1, 1]. The Olympus view was run without `--stand`, so its gains were D65. The light itself is right: at the Valley View (sun 64.4 deg, AOD 0.050), libRadtran's global horizontal irradiance in linear Rec.709 is [178.9, 160.4, 149.4] (g/r 0.896, b/r 0.835, CCT 5,836 K, `$STW_DATA/refs/valley-view/lrt/valley_ref.json`). The engine's grey-card light behind its gains is g/r 0.904, b/r 0.846, CCT 5,883 K. Sun at 21 deg has not been checked against libRadtran.

Every real camera white-balances: phones and compact cameras by default, and the bench's reference photos were all taken on auto white balance. The eye adapts too, through chromatic adaptation. A daylight frame shown with D65 gains therefore has a colour cast that neither a photo nor an observer on the ground would see. The two paths also disagree with each other: the same ground looks warmer in a Dive still than in a Valley View still.

## Decision

1. Auto white balance to the light at the camera (`--wb scene`) becomes the camera observer's default in every view, the Dive included. `--wb d65` keeps fixed D65 gains for colour checks of the light itself (terrain-0017's kind of measurement).
2. Until a human accepts this ADR, the default stays as it is: AWB is on with `--stand` and with `--exif`, and off elsewhere.
3. Physics checks of scene colour (light or albedo) read `color.hdr`, or render with `--wb d65`. They never read a white-balanced display image.

## Evidence (camera-optics-0003, L40S)

- Dive stills (`--shots 0,600,1200,1800,2400,3600 --warm 30 --size 960x540`), D65 vs scene AWB: gallery `1012-dive-awb-before-after.jpg`. Both pass `orbit_shots_check.py`. Frame means are 0.340 / 0.317 / 0.299 with D65 and 0.338 / 0.314 / 0.295 with AWB at 1,800 / 2,400 / 3,600. From orbit the AWB frames are visibly bluer: the grey card's light there is the unscattered sun, which is warmer than D65, so the gains lift blue.
- Valley View: the gains settle at R 0.904, B 1.068 after the SH9 sky arrives (frame 0 shows [0.873, 1, 1.159] before it does).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep D65 everywhere outside the Valley View | No camera or eye sees daylight that way, and the Dive would disagree with the Valley View about the colour of the same ground |
| Fixed "daylight" preset gains (5,500 K) | Closer than D65 at midday, but wrong at sunrise, sunset and in shade, where a camera's AWB tracks the light |
| Full camera AWB algorithm on image statistics (grey world, gamut) | Real cameras do this, and it is scene-dependent and less predictable. Balancing to the known light at the camera is the ideal AWB; measuring how far real cameras miss it is later work (the HDR+ pairs show about 3% residual R/G and B/G after the phone's own WB) |
| Eye observer chromatic adaptation (von Kries on cone signals) | The right model for the eye observer; this ADR covers the camera observer only |

## Consequences

- The Dive's golden stills change colour, by small amounts at the surface and visibly in orbit. Re-baseline the colour gates and run `orbit_shots_check.py` after merging.
- One code path for camera white balance. Light-colour checks have to use `--wb d65` or `color.hdr`.
- At orbit the "light at the camera" is the top-of-atmosphere sun. Whether an astronaut's camera balances like that, or to the lit Earth below, is an open question. Photos from the ISS (white-balanced by NASA's processing) are the reference to check against.

## How we would know we were wrong

- Photo-matched views with AWB show a systematic colour cast against their photos. For example, the engine is bluer than auto-white-balanced reference photos at low sun, which would mean cameras keep some of the light's warmth.
- Owner or observer studies prefer D65 renders of sunrise and sunset, because real photos keep the golden-hour cast. Many camera AWBs deliberately preserve it, so a "keep x% of the cast" factor may be needed.
