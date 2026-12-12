# ADR 0032: Sky polarisation output from atmosphere, for a circular polariser in camera-optics

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** atmosphere (new output), camera-optics (new consumer), render-core (one transient target)

## Context

The owner's Wasatch hero shot (docs/goals/wasatch-hero-shot.md) and task camera-optics-0014 ask for a physically based circular polariser (CPL). Landscape photographers use one on most shots, so it is valid for photo matching too, not only for the cinematic look. What it does physically:

- A CPL is a linear polariser followed by a quarter-wave plate. The camera sees only the linear polariser's effect: it passes `(I - P)/2 + P cos^2(phi - chi)` of a beam with radiance `I`, linearly polarised radiance `P = DoP * I` and angle of polarisation `chi`, at filter angle `phi`. Turned for maximum effect it removes the polarised part, `(I - P)/2`, against `I/2` for unpolarised light: a darkening of `1 - DoP` relative to the rest of the frame, plus the filter's own 1.3 to 1.6 stop loss, which exposure compensates.
- Clear sky: single Rayleigh scattering gives `DoP = sin^2(theta) / (1 + cos^2(theta))` at scattering angle `theta` from the sun, 1 at 90 deg, with polarisation perpendicular to the scattering plane (sun, observer, view direction). Multiple scattering, aerosols and ground reflection lower the maximum to about 0.6 to 0.8 in clean air and less in haze, and move neutral points (Arago, Babinet, Brewster) off the sun-antisun line (Coulson 1988, "Polarization and Intensity of Light in the Atmosphere", A. Deepak; all-sky imaging: Pust and Shaw 2008, Applied Optics 47(34):H190, UNVERIFIED page; Horvath and Varju 2004, "Polarized Light in Animal Vision", Springer, ch. on the sky; UNVERIFIED exact values).
- Terrain seen through haze: the in-scattered airlight between the camera and a distant ridge is polarised like the sky in that direction, the attenuated surface radiance mostly is not. Cutting the airlight is half of why photographers use a CPL on distant mountains ("less haze glare", the goal doc).

What camera-optics can see today is `color.hdr` (total radiance), `vis.depth` and the Sun direction. Total radiance does not say how much of a pixel is polarised: for a ridge at 20 km, `color.hdr` is surface times transmittance plus in-scatter, and only atmosphere knows the split. Its sky-view LUT already separates Rayleigh single scattering plus multiple scattering (layer 0) from aerosol single scattering (layer 1), but not Rayleigh single scattering from multiple scattering, and its aerial-perspective volume carries total in-scatter only. So the polariser needs a contract change in atmosphere. Rule 6: we propose it rather than reach into atmosphere's internals. The cinematic look of camera-optics-0014 ships without the polariser.

## Decision

1. **atmosphere publishes `atmosphere.polarised`:** a transient `Rgba16Float` target at render resolution (or at the sky-view and aerial-perspective resolutions, resolved per pixel by atmosphere's own composite pass, whichever is cheaper), written by the same pass that writes sky and aerial perspective into `color.hdr`:
   - rgb: linearly polarised radiance `P` of the atmospheric part of the pixel (sky, or in-scatter in front of a surface), W m^-2 sr^-1 per Rec.709 channel times `pre_exposure`, so `P <= color.hdr` per channel;
   - a: angle of polarisation `chi` in the image plane, radians from the image x axis, in [0, pi).
   First slice: single-scattering Stokes `Q, U` from the Rayleigh term (exact geometry, `chi` perpendicular to the scattering plane) and from the aerosol term with its tabulated phase's polarisation (a Mie `P12/P11` table next to `atmosphere.mie_phase_lut`); multiple scattering treated as unpolarised. That over-estimates nothing: real skies are less polarised than single scattering, never more, and the measured maximum (below) bounds the error.
2. **camera-optics adds the filter** in `camera_optics.observe`: `c = c_total - P + P cos^2(phi - chi)` per channel, with `phi` the filter angle (`--polariser off|max|DEG`; `max` rotates for the strongest darkening at the frame centre, as a photographer does), then exposure compensated by the filter factor. Off by default; on is valid in photo matching when the photo's EXIF or notes say a CPL was used.
3. **Validation before merge:** sky DoP against the angle from the sun at the owner view and vv014 (Rayleigh shape, maximum at 90 deg), and the measured maximum DoP of a clear sky (0.6 to 0.8 at low AOD, falling with AOD) against an all-sky polarisation measurement (Pust and Shaw 2008, or a polarised libRadtran MYSTIC run at the same AOD; libRadtran is installed for camera-optics-0010, its MYSTIC polarisation mode is not yet checked).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| CPL inside camera-optics from `vis.depth` and the Sun direction: Rayleigh DoP times a tuned maximum on sky pixels only | Duplicates atmosphere's physics in another layer with a hand-tuned maximum; leaves the in-scatter on terrain untouched, which is half the photographic effect; wrong under clouds and near the horizon where multiple scattering dominates. Kept only as the validation curve shape |
| Full vector radiative transfer (Stokes I, Q, U) in the LUTs | Correct for multiple scattering and neutral points; 3x the LUT memory and work. Later, if the single-scattering slice misses the measured DoP by more than 0.1 |
| A "polariser" as a saturation and contrast grade | A game effect (camera-optics README): it darkens the wrong parts of the sky and cannot cut haze on terrain |

## Consequences

- atmosphere: one more target written by its composite pass (budget estimate under 0.05 ms at 1080p on the 4070 SUPER; to be measured), plus a Mie polarisation table (precomputed, small).
- camera-optics: one texture read and a few ALU ops in `observe`, well under the 0.1 ms the task allows.
- Clouds and water are unpolarised in the first slice (clouds nearly are; water glare is a real CPL effect and belongs to the water layer later).

## How we would know we were wrong

- Validation misses: the engine's clear-sky DoP maximum outside 0.55 to 0.85 at AOD 0.05, or its location more than 10 deg from 90 deg off the sun.
- A photo taken with a CPL matches better with the camera-optics-only approximation than with the atmosphere output (would mean the in-scatter term is wrong).
- The extra target costs more than 0.1 ms at 1080p.
