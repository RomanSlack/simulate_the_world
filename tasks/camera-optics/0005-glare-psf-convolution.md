---
id: camera-optics-0005
layer: camera-optics
title: Energy-conserving glare: eye PSF (CIE 146, corona) and lens veiling glare as image convolution
status: open
owner:
branch:
claimed_at:
depends: [camera-optics-0001]
metric: optics.glare_veil_err
---

## Goal

Replace "analytic Sun and Moon only" glare with a convolution of all bright pixels by the observer's PSF: CIE 146 plus ciliary corona for the eye (Spencer et al. 1995; Ritschel et al. 2009 for the temporal flicker), the lens's veiling glare and aperture diffraction for the camera. No threshold-and-Gaussian bloom.

## Context

- README "What is physical and what is a game effect".
- Budget 0.10 ms at 1080p. Options: FFT at quarter resolution for the wide tail plus a small direct kernel for the core; or a mip pyramid with per-level weights fitted to the PSF.
- Energy check: the PSF integrates to the measured scattered fraction (a few % for a young eye; age term of CIE 146).

## Acceptance criteria

- `optics.glare_veil_err` <= 10% at 1, 3, 10, 30 deg from a point source.
- Pass time p99 <= 0.10 ms under `tools/gpu-lock`, at full clock.
- Gallery: Sun near the Wasatch skyline, eye vs camera.
