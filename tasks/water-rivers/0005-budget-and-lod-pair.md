---
id: water-rivers-0005
layer: water-rivers
title: Coverage line at B1 to B2 and the line-to-ribbon handoff (consistency contract)
status: open
owner:
branch:
claimed_at:
depends: [water-rivers-0004]
metric: rivers.coverage_consistency
---

## Goal

Sub-pixel rivers (the Jordan from 2 to 20 km, creeks from 1 to 8 km) as an analytic coverage line in the water material resolve, cross-faded to the ribbon at 1 to 2 px width, with foam and standing-wave slope variance moved into the BRDF so mean radiance is preserved.

## Acceptance criteria

- `rivers.coverage_consistency`: water area within 2%, luma step at the handoff <= 0.5 8-bit levels (ADR 0010) on `lod-pair-jordan` and `lod-pair-bcc`.
- Cost of the line evaluation reported (target <= 0.05 ms on frames where it is active).
