---
id: materials-0007
layer: materials
title: Rule 9 detector in the bench (materials/flat_share along the Dive)
status: open
owner:
branch:
claimed_at:
depends: [materials-0002]
metric: materials/flat_share
---

## Goal

Make "no flat surfaces" (AGENTS.md hard rule 9) a number the gate can see: share of geometry pixels whose 8 x 8 neighbourhood display luma has a standard deviation under 1 8-bit level, on live-engine stills along `dive-orbit-to-summit`, reported per band.

## Acceptance

- Metric computed by a bench tool from `stw --headless --shots` output; method and threshold in the layer README.
- Baseline (detail off) and current (detail on) reported per band; the threshold calibrated on the held-out talus photos (what share of a real photo's pixels is that flat).
