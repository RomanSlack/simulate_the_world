---
id: camera-optics-0007
layer: camera-optics
title: Microscope observer for B6: NA-limited PSF, depth of field, instrument switch
status: open
owner:
branch:
claimed_at:
depends: [camera-optics-0001]
metric: optics.microscope_cutoff_err
---

## Goal

An `Observer::Microscope { objective: (magnification, NA), illumination: Reflected | Transmitted, then eye or camera }` whose PSF and depth of field follow wave optics, and a visible instrument switch (eye, loupe, microscope) at the B5/B6 boundary.

## Context

- README "The microscope (B6)" and open question 1 (reflected light on the intact blade vs a peel).
- Abbe cutoff 2 NA / lambda; depth of field lambda n / NA^2 + n e / (M NA). For 10x/0.25: 1.1 um resolution, 8.8 um wave-term depth of field.
- S8 found the missing piece is optical sectioning: out-of-focus cell layers must blur by depth, not by a single screen-space gather.
- Illumination is a scene change: coordinate with `micro-plant` and `lighting-gi` (contract request, not a reach into their code).

## Acceptance criteria

- `optics.microscope_cutoff_err` <= 5% on a synthetic line-pair target for 4x/0.10, 10x/0.25 and 40x/0.65.
- Rendered depth of field on a tilted target within 10% of the formula.
- Gallery: the S8 stoma at 10x/0.25 reflected light vs transmitted peel.


## Lead note (2026-12-11)

Instrument decided (camera-optics README open question 1): transmitted brightfield of an epidermal peel is the default hero view, taken as a recorded world event (peel patch on that blade); reflected light is a second mode and must pass a realism check against reference micrographs before it ships.
