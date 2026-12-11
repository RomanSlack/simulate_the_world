# ADR 0002: The world is an address-keyed refinement tree with a consistency contract

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** all layers, `procgen-core`, `streaming`, `render-core`

## Context

The camera spans 12 orders of magnitude. Content must be identical every visit, on every machine, generated on demand, owned by many independent agents, and free of visual jumps between scales. Research: [../research/02-multiscale-rendering.md](../research/02-multiscale-rendering.md).

## Decision

1. All content lives in a refinement tree addressed by integer keys: `(face, level, x, y)` on a cube-sphere for terrain-attached content, extended with `(object id, part, u, v)` for object-attached content.
2. All randomness is `hash(key, layer_id, world_seed)`. Seeding from float positions is forbidden.
3. Layers provide pure generators: `generate(key, seed, inputs, events, parent_payload: Option) -> payload`. `events` is the ordered list of world-state events for this key (ADR 0007), empty by default; with no events the output is the pure base world. A generator whose output is closed-form in (key, data) **must** evaluate absolutely and must not read `parent_payload`; generators that genuinely refine their parent may read it and must document the latency of the dependency chain. No global mutable state, no clock. *(Amended 2026-12-10 by [ADR 0006](0006-cell-keys.md); the original form was `generate(parent_payload, key, seed, inputs)`.)*
4. Every generator satisfies the **consistency contract**: aggregating its children reproduces the parent (height, coverage, mean albedo, normal distribution, transmittance) within a tolerance its tests enforce.
5. Generated payloads are cached in GPU pools keyed by address. When the generation budget is exhausted, the parent keeps rendering.

## Alternatives considered

| Option | Why not |
|---|---|
| Scene graph of placed objects | Cannot hold a planet's worth of grass; placement would not be reproducible across zoom levels |
| Seeding from world positions | Float rounding differs by zoom level and platform; breaks "same blade every visit" |
| Independent LOD per layer | Every layer would invent its own addressing and caching; swarms would collide and bands would not line up |

## Consequences

- Determinism and caching come for free; parallel ownership is natural.
- Dynamic simulation must be expressed as functions of `(key, time)` or as deterministic fixed-step sims behind a contract.
- The consistency-contract loss becomes a first-class bench metric for every generator.

## How we would know we were wrong

A layer cannot express its content as a pure generator without unacceptable cost, or the consistency contract cannot be met without visible artifacts.
