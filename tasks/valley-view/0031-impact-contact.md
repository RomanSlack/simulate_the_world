---
id: valley-view-0031
layer: valley-view
title: Resolve rock wedges at the intermediate waterfall impact
status: open
owner:
branch:
claimed_at:
depends: [valley-view-0030]
metric: waterfall/impact_occlusion_px
---
Separate the river and rock layers in pose 673. Reduce the largest blue-black wedge in the impact crop by at least 30 percent without washing out the rest of the bank. Inspect the front waterfall, intermediate ledge and lower pool.

Paused on 2026-12-13. The largest component in 673 is 272 pixels. Target 190 or fewer. Trial eee8d509 reached 687 and was reverted. See [controls and crop](../../docs/research/water-motion-0013.md#intermediate-impact-680-to-685) before testing another shape change.
