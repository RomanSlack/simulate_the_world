---
id: water-lakes-0017
layer: water-lakes
title: Route surface water into streams and lake receivers
status: claimed
owner: Codex
branch: water-lakes/0017-runoff
claimed_at: 2026-12-12T23:02:00-07:00
depends: [water-lakes-0015, water-rivers-0010]
metric: water/runoff_mass_error
---

Prototype a bounded rain and spring event over measured terrain using the app's
terrain, material and hydrology contracts. In apps/stw and water-lakes, preserve
water volume, account for infiltration, open edges and inflows, and compare dry
and wet states on multiple surfaces. Check fixed-clock replay, lake response,
shader cost and 1080p pacing. Keep experimental controls opt-in.
