---
id: lighting-gi-0016
layer: lighting-gi
title: Close more of the mountain cast-shadow gap and cut the horizon fill-in time
status: claimed
owner: claude-agent-shadow1
branch: lighting-gi/0016-shadow-gap-converge
claimed_at: 2026-12-12
depends: [lighting-gi-0014]
metric: owner-view shadow amount vs examples/shadow-ref.rs (0.61 at 20:30 MDT after 0014) and frames until the range's shadow settles (393 after 0014)
---

## Goal

lighting-gi-0014 left the owner view at 0.61 (20:30 MDT) and 0.51 (19:45) of the CPU ray-cast
shadow amount, with horizon pages converging in 393 frames (6.5 s live, and 400 warm frames
for every still). Close more of the gap and converge faster, with `lighting.horizon` inside its
ADR 0019 slice (1.60 ms on job frames).

## Options (lead, 2026-12-12)

More page slots than 128 and a cheaper page build (lighting-gi-0009's sweep); pages prioritised
by screen coverage; an exact short-range march against the height field where the page method
caps out (touches `sun_vis.slang`: coordinate with terrain5's lighting-gi-0015 through the lead).

## Acceptance

- shadow-ref at 15:00, 19:45 and 20:30 MDT, before and after.
- Frames to converge before and after (shadow amount within 5% of its final value).
- `lighting.horizon` p99 within 1.60 ms (L40S, exclusive, clocks logged); `lighting.sun` within 1.10 ms.
- vv001, vv009, vv014 not worse; orbit_shots_check 6/6; gallery before/after.
