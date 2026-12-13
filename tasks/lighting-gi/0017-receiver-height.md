---
id: lighting-gi-0017
layer: lighting-gi
title: Start near terrain rays above the ground on protruding surfaces
status: claimed
owner: Codex
branch: lighting-gi/0017-receiver-height
claimed_at: 2026-12-12T19:53:00-07:00
depends: [lighting-gi-0010]
metric: olympus/ribs_sun_disagreement
---

Use the Olympus ribs path at 1280x720 step 4, 00:15 UTC, path frame 2512.
Compare sun visibility after approach from 0 vs 2000 with identical options.
Depth agreeing to 0.1% should not receive opposite sunlight. In the interior
of the south-facing block (x 1051..1064, y 460..480), target under 0.05
absolute difference, with no increase in full-frame mean absolute difference.
Check terrain shadow retention and time the full 1080p orbit separately.
