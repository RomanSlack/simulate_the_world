---
id: time-slider-0007
layer: time-slider
title: Night sky dome brightness: airglow and zodiacal light
status: open
owner:
branch:
claimed_at:
depends: [time-slider-0005]
metric: zenith night-sky brightness, moonless (mag/arcsec^2 V), vs a dark site
---

## Goal

The moonless sky dome has the natural night-sky brightness of a dark site (about 21.6 to 22 mag/arcsec^2 V at the zenith, brightening toward the horizon by the van Rhijn factor, with airglow's green 557.7 nm and red 630 nm lines), and the zodiacal light along the ecliptic, so the land is silhouetted against a faintly glowing sky instead of black.

## Context

time-slider-0005 put a neutral 0.002 lx floor on the ground light only (Schlyter via Wikipedia "Lux"); the sky dome draws no airglow, so the sky behind ridges is black except for stars and the Milky Way. Source values to check before building: Leinert et al. 1998 (A&AS 127, 1, "The 1997 reference of diffuse night sky brightness") for airglow and zodiacal light; Walker / Sky Quality Meter data for dark-site zenith values. Touches celestial (sky pass) or atmosphere: list files with the lead first.

## Acceptance

- Zenith luminance moonless within 0.3 mag/arcsec^2 of the sourced dark-site value, horizon/zenith ratio within 30% of van Rhijn plus extinction.
- Moonlit sky still dominated by scattered moonlight (time-slider-0005).
