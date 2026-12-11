---
id: camera-optics-0004
layer: camera-optics
title: Eye observer psychophysics conformance suite (TVI, acuity, mesopic, dark adaptation, rod colour)
status: open
owner:
branch:
claimed_at:
depends: [camera-optics-0001]
metric: optics.psychophysics_err
---

## Goal

A bench scene of gratings and patches from 10^-5 to 10^4 cd/m^2 and a scorer that checks the eye observer against published psychophysics, so the eye model is climbed against data, not against photographs.

## Context

- README metrics table; open questions 3, 5, 6.
- Verify the Ferwerda 1996 TVI constants against the original paper (the PDF was unreachable on 2026-12-10).
- Data: Blackwell and Hecht TVI (via Ferwerda 1996), Shlaer 1937 acuity (via Larson et al. 1997), CIE 191:2010 mesopic photometry, Hecht, Haig and Chase 1937 dark adaptation, Cao, Pokorny, Smith and Zele 2008 rod contributions to colour.
- Replace the linear rod recovery with Lamb and Pugh's rate-limited rhodopsin model so full dark adaptation takes 30 to 40 min.

## Acceptance criteria

- `optics.psychophysics_err`: each curve within 0.1 log unit, or the deviation explained.
- `optics.dark_adaptation_err`: break 12 to 13 min after bright light and full adaptation within 30 to 40 min.
- Every constant in `src/eye.rs` either cited and verified or marked UNVERIFIED with a reason.
