---
id: trees-conifer-0015
layer: trees-conifer
title: "Mountain forests seen from the valley: visible stands of conifer, aspen, maple and oak on the Wasatch at 3 to 20 km"
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0015-valley-view-mountain-forest
claimed_at: 2026-12-11
depends: [terrain-0016, ecology-0009]
metric: mountain-band texture and colour vs clean summer photos (vv014 Mt Olympus 3 km, vv007 Lone Peak 13 km): local contrast spectrum, dark-stand fraction, CIELAB; GPU p99 at the Valley View
---

## Goal

The owner: "especially those trees on the mountains". From the standpoint (docs/goals/valley-view.md) the Wasatch slopes at 3 to 20 km carry Gambel oak and bigtooth maple thickets, Douglas fir and white fir on north aspects and in draws, aspen, and subalpine fir and spruce higher up. In real photos (vv014) these read as dark, textured, clumped stands with sharp edges against grass and rock, tree-scale speckle and self-shadowing on sunlit slopes, stand boundaries following aspect and drainage. The engine shows smooth albedo colour only (terrain-0016 adds June greenness).

Trees there are 0.3 to 5 px wide, so the answer is probably not per-tree geometry everywhere: find the method that reproduces what the eye sees at these distances (canopy-scale shading, crown shadows, clumping and gaps, aspect-driven stands from ecology's field) inside the budget, prefiltered (ADR 0010), mean-preserving against the albedo (rule 4), planet-fixed (ADR 0009). Consider ecology-0008 (far-field material) and trees-conifer-0008 (gap fraction) and whether this belongs there; nearer stands (under 3 km) may use real instanced trees (trees-broadleaf has an instancing path; trees-conifer has archetypes).

## Acceptance

- Live engine stills at the owner view and a vv014-matched view, side by side with the photos, with the metrics above, before/after.
- Cost on the Valley View profile measured; Dive unchanged or explained.
