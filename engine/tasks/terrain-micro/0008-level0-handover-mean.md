---
id: terrain-micro-0008
layer: terrain-micro
title: Micro ground mean must match terrain's base at the level-0 handover (+18 codes at frame 4700)
status: open
owner:
branch:
claimed_at:
depends: [terrain-micro-0005]
metric: consistency block-mean (detail on minus off, 8-bit codes after 0.18 exposure normalisation)
---

## Goal
Rule 4 at the level-1 to level-0 handover: micro's mean albedo times sun must equal terrain's base shading where micro fades in. Measured +18.3 codes at frame 4700 and -16.3 at 5300 after 0005's Newton fix (the GPU now draws block faces correctly; the CPU tables were already right).

## Acceptance
- Extend the pop and consistency checks to cover the level-1 to level-0 distance band (today's 3400 to 5300 range never crosses level 0).
- Match tables row 0 (mean albedo x sun) to terrain's albedo there; |consistency| under 3 codes at 4700 and 5300.
- Pop gate passes across the handover.
