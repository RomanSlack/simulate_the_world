---
id: time-slider-0001
layer: time-slider
title: Audit sunset, twilight, night and cloud LOD transitions on the Dive and at the owner pose
status: claimed
owner: claude-agent-tod1
branch: time-slider/0001-sunset-night-audit
claimed_at: 2026-12-12
depends: []
metric: dive/clouds_pop_ratio (frame-to-frame cloud change at hand-offs vs its local median); owner-pose night luminance vs measured night levels
---

## Goal

Measure, before changing anything, how the live engine (`apps/stw`) looks and behaves:

1. Through The Dive with `--clouds` at day, sunset and night: where the cloud representation changes (clipmap levels baked as the camera descends, re-anchor, the B0 column light vs the cone march, the near/far segment split, the 10 to 15 km light blend) and whether those hand-offs pop.
2. At the Valley View owner pose (stand 40.701214,-111.858794,156, eye 2 m) at golden hour, sunset, civil twilight, nautical twilight, a moonlit night and a moonless night: clouds at sunset, what the night shows (moon, stars, airglow, moonlit terrain).

## Acceptance criteria

- Contact sheets in the gallery with honest captions (live engine, L40S).
- A per-frame cloud-change series along the Dive with the hand-off frames marked, and the largest spikes quantified (mean absolute change in 8-bit luma of the cloud contribution, ratio to its local median).
- Night and twilight luminance at the owner pose compared with published levels (moonless dark sky about 1.7e-4 cd/m^2 at the zenith, full-Moon illuminance about 0.1 to 0.3 lx on the ground).
- A ranked gap list with numbers sent to the lead; follow-up tasks filed.

## Notes

- Owner request 2026-12-12 (smoother cloud LOD in the Dive; sunset and night; then a time-of-day and season system). The control system itself is time-slider-0002 (ADR first).
- Do not edit `layers/clouds` (clouds-0016 is in it) without going through the lead.
