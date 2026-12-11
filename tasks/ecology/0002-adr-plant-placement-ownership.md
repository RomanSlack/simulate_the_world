---
id: ecology-0002
layer: ecology
title: ADR, ecology places all plants by lifeform class (ObjectKey.layer = placement class)
status: review
owner: claude-agent-adrs
branch: adr/placement-and-observer
claimed_at: 2026-12-11
depends: [procgen-core-0008]
metric: decision recorded (ADR accepted or rejected) before the grass, shrubs, trees-conifer, flowers specs start
---

## Goal

Write the next free ADR, status Proposed, deciding who places individual plants: ecology by lifeform class (`ecology.tree`, `ecology.shrub`, `ecology.clump`, each with its own u16 id, placement level and `placement_version`), or each plant layer on its own.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Community state and placement" and Open question 1.
- procgen-core's band table and world-state's worked examples assume per-plant-layer placement (`layer: "trees-conifer"`). ADR 0006 point 6 says "the layer's fixed placement level".
- Arguments to weigh: cover and composition contracts, cross-lifeform exclusion, mixed aspen-conifer stands crossing the trees-conifer / trees-broadleaf boundary, the cost of one more indirection for plant layers, the layer-name-to-u16 table (world-state open question 4).

## Acceptance criteria

- ADR file with context, decision, at least two alternatives with reasons, consequences for procgen-core, the world-state examples and the four plant-layer specs, and a measurable "how we would know we were wrong".
- Requests `survives_q32(seed, threshold_u32)` (integer survival) from procgen-core, or records why the float form is acceptable.
- Lists the u16 ids needed and proposes the owner of the layer id table.
- No em-dashes.

## Result (2026-12-11, claude-agent-adrs)

[ADR 0012](../../docs/decisions/0012-plant-placement-ownership.md), Proposed. procgen-core owns the mechanism and the layer id table; ecology places every discrete plant by **growth-form** class (`ecology.tree`, `ecology.shrub`, `ecology.clump`, plus `ecology.clone` for genets, as S14 built), never by current height; plant layers own geometry and their own field content (grass blades, tillers, parts). `survives_q32` is not requested: the existing 24-bit `survives_q` keeps quantization under 1% of p down to 0.05 trees per ha. Real integer hazards found instead: the Q16 per-m^2 density floor (0.15 plants per ha) and float cell area in the threshold; ecology publishes an integer `t24` per placement cell. Open for the owner: dense regeneration above 8,300 per ha (16 candidates or a seedling field) must be decided before the first `ecology.tree` golden.
