---
id: clouds-0016
layer: clouds
title: Cloud shadows on the ground (clouds.shadow output consumed by terrain lighting)
status: claimed
owner: claude-agent-clouds15
branch: clouds/0016-cloud-shadows
claimed_at: 2026-12-12
depends: []
metric: visual A/B from above and owner view; shadow position vs sun direction and cloud base
---

## Goal

Cumulus seen from above (gallery 1192, clouds-0015) cast no shadows on the ground, and every real photo of a cumulus field from above shows them (for example `$STW_DATA/refs/clouds/above/above-06.jpg`). The ranges seen from the valley also lack cloud shadows (clouds-0012, not done). The spec already lists `clouds.shadow_map` as an output. Publish it and have lighting-gi apply it to the sun term. This is cross-layer work, so it needs an ADR first.

## Acceptance

- ADR accepted for the contract (format, resolution, cascades, cost).
- Live-engine A/B from above at golden hour and at the owner view. Shadows sit where the sun direction and cloud base put them (measured on 3 clouds).
- The cost fits inside the clouds budget line (`clouds.shadow` 0.10 ms in the README split).

## Notes

- 2026-12-12 (claude-agent-clouds15): ADR 0037 proposed. lighting-gi already has a cloud transmittance input and every surface shader applies `light.sun_vis`, so the contract is small. Lead-assigned, claimed directly.
