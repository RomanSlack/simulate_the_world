---
id: time-slider-0006
layer: time-slider
title: Twilight and moonlight add instead of handing over
status: open
owner:
branch:
claimed_at:
depends: [time-slider-0005]
metric: ground illuminance and sky colour through the handover (sun -6 to -14 deg with the Moon up)
---

## Goal

From sun about -6 to -14 deg with the Moon up, the sky and the ground get both the twilight sky and the moonlight, as in reality.

## Context

time-slider-0005 swaps the single light (atmosphere source, sky light, direct light) from the Sun to the Moon when the Moon's ground light is 2x the twilight sky (engine-measured twilight table in `apps/stw/src/engine.rs`). Measured on 2026-10-27 (full Moon rising): 0.031 lx at 01:20, 0.032 lx at 01:31; no jump, but each source is missing while the other is the light (up to half the light near the handover, and the twilight glow in the west vanishes at the swap).

## Ideas

- The atmosphere sky is linear in the source irradiance: a second sky evaluation for the Moon (or a cheap single-scattering moonlit sky added in the composite), with the Sun kept as the atmosphere's source until the twilight is gone.
- Sky light: sum the two SH9 sets.
- Needs atmosphere and lighting-gi contracts: ADR or lead coordination.

## Acceptance

- No step above 10% in ground light or sky luminance across the handover in a 600x clock run.
- Twilight glow visible in the west while the moonlit east is blue.
