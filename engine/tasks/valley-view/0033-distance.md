---
id: valley-view-0033
layer: valley-view
title: Integrate distant riparian crowns, valley floor and upper cloud detail
status: review
owner: codex
branch: valley-view/0033-distance
claimed_at: 2026-12-14
depends: [grass-0007]
metric: valley-view/midground_contrast
---

Use the Millcreek May walk on grass-0007. Evaluate the distant broadleaf
prefilter, grass canopy and high cloud sheet in their respective shaders.
Measure crown green excess, distant grass texture, sky structure and
motion stability at matching poses. Keep this a proposal under ADR 0081.

## Review

[Gallery](../../gallery/2026-12-14/distance/index.md) and
[measurements](../../docs/decisions/0081-millcreek-distance.md).
Mean distant floor contrast rose from 0.0384 to 0.0616. Raw frame change
also rose from 0.642 to 0.714. Check motion against a supersampled reference
before promotion. The L40S timing gate was invalid. ADR 0081 remains proposed.
