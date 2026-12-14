---
id: clouds-0029
layer: clouds
title: Separate mixed-phase inflow and crown advection
status: claimed
owner: Codex
branch: clouds/0029-storm-wind
claimed_at: 2026-12-13T18:06:51-07:00
depends: []
metric: clouds/deck_shear
---

Use the low and middle winds to move the erosion and crown fields relative to the deck. Verify zero relative displacement in uniform wind, a midpoint that follows the prescribed wind, and opposite response when the shear reverses. Check winter optical depth, parity, live stills and GPU timing with the valley rain run.
