---
id: trees-broadleaf-0004
layer: trees-broadleaf
title: Crown lighting of explicit trees (self-shadow, translucency, sky occlusion, hotspot, clump texture)
status: claimed
owner: claude-agent-treelight1
branch: trees-broadleaf/0004-crown-lighting
claimed_at: 2026-12-12
depends: []
metric: crown sunlit/shaded luminance ratio, shaded-side hue shift, interior darkness and clump-scale texture vs photo crops (layers/trees-broadleaf/tools/crown_stats.py)
---

## Goal

Owner, 2026-12-12: "keep cooking on the tree lighting." The explicit valley trees (cottonwoods, box elder, willow, Gambel oak, and the near conifer instances that share `leaf_fs`) read as flat, saturated green lollipops. Real sunlit cottonwoods at 50 to 500 m show a bright yellow-green sunlit side with clump texture, a much darker blue-shifted shaded side and dark interior, backlit glow, holes, and a strong cast shadow.

## Method

Measure first: matched crops of trees at about 50, 200 and 500 m in the owner view (3 pm, golden hour, backlit) against photo crops (vv002, vv003, never vv001's ballast foreground). Stats per crown: sunlit/shaded luminance ratio (p90/p10 of crown luminance), hue (b/g, r/g) on the two sides, interior darkness, sky-hole fraction, band-pass energy at the clump scale. Then one measured change at a time: crown self-shadow, translucency from sourced leaf optics, sky occlusion inside the crown, hotspot, clump texture; all prefiltered (ADR 0010), far mean held (rule 4).

## Acceptance

- Crown p90/p10 luminance ratio and shaded-side b/g move toward the photo values at 50 and 200 m, measured, in the gallery with photo / before / after crops at 3 pm, golden hour and backlit.
- Crown mean luminance at 500 m within 10% of before (rule 4, far-field consistency) unless the photos say the mean was wrong.
- trees_broadleaf pass time within its 2.0 ms slice (L40S shared, then the 4070 when the lead schedules).
