# ADR 0033: River channels across layers (terrain bed, riparian distance, river mouths, river body kind)

**Status:** Proposed
**Date:** 2026-12-12
**Affects:** `water-rivers`, `terrain`, `ecology`, `water-lakes`, `ocean` (shared water surface), `soil`, `trees-broadleaf`, `sound-water`

## Context

`water-rivers` reached M1 with a measured stream network for the Salt Lake region ([research 10](../research/10-flowing-water.md), [layer spec](../../layers/water-rivers/README.md)): 1,722 km of channel wet on 21 June, with discharge, width, depth, velocity and bed class per reach. Four other layers touch the same channels and today each guesses:

- `terrain` adds zero-mean procedural refinement below data resolution (centimetres to decimetres). Inside a creek that pokes rock through the water surface, and nothing keeps the bed below the water.
- `ecology` places riparian communities from its own proxy, distance to a D8 channel of 2 km^2 on 30 m data (ecology-0009), which is not the channel the water is drawn in.
- `water-lakes` needs to know where rivers enter lakes (delta plumes, brackish IOPs at the Jordan's mouth, levels).
- `ocean` owns the one `water.surface` pass and body table; its `WaterBody.kind` has no river.

## Decision

1. **Water surface on the terrain, bed kept below it.** `water-rivers` publishes per terrain page a channel segment list (centreline, half-width, water surface height, depth). Within the wetted width `terrain` applies only the non-positive part of its procedural refinement and lowers the surface by `depth` times a bank profile (full depth at the centreline, zero at the bank, smooth), faded to zero at data levels where the lidar already shows the trough (the lowering is applied only below data resolution). Terrain stays the single source of "where the ground is"; its lidar metrics are unchanged because data levels are untouched.
2. **One distance to water.** `water-rivers` publishes `distance_to_water_m(pos, t)` and per-reach discharge; `ecology` uses it (and `water-lakes`' `shore_signed_distance_m`) for riparian and wetland communities instead of its own D8 proxy, and `soil` for wet banks.
3. **River mouths.** `water-rivers` publishes `mouths()` (reach, position, discharge, receiving body); a river ends where `water-lakes::water_at` says the lake begins, and `water-lakes` reads mouths for plumes and brackish water.
4. **Rivers are rows in the shared body table.** `ocean`'s `WaterBody.kind` gains `5 = river`; river pixels are shaded by `water.surface` with the river's slope budget (Froude- and flow-driven instead of wind-driven) and its IOP set. River cost is a sub-line of `pass.water` (<= 0.15 ms of the 0.4 ms).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Carve every channel into terrain's heights | Changes terrain data levels and its lidar metrics; the lidar already contains the trough; costly to keep consistent across levels |
| Rivers as their own full-screen pass | Duplicates the water BRDF, sky and depth traffic of `water.surface`; two passes at B2 where lakes and the Jordan coexist |
| Ecology keeps its own channel proxy | Riparian trees would stand in the water or 30 m from it; two definitions of "the creek" |
| Float the water surface a few cm above the terrain instead of lowering the bed | Visible step at the banks at B4; does not cure decimetre refinement |

## Consequences

- `terrain` gains a read of the river segment lists in its refinement (generation phase) and a contract test (no terrain above the water surface inside the wetted width at levels >= data level + 1).
- `ecology` re-derives riparian placement from the published distance; a field rebuild.
- `ocean` adds a body kind and a slope-budget branch; `water-lakes` reads mouths.
- `water-rivers` must keep segment lists small (target under 50 MB for the region) and deterministic.

## How we would know we were wrong

- `terrain` cannot apply the channel mask within its generation budget (0.3 ms), or the bank profile shows a visible seam at the data-to-procedural handoff (`terrain/pop_px_p99` regresses).
- Lidar troughs prove too shallow or offset so the water floats above or sinks below the banks (`rivers.surface_monotone` and a bank-gap metric fail): then carving at data levels becomes necessary after all.

## Review notes

- **2026-12-12, `water-lakes` (owner of the running `water.surface` pass, branch `water-lakes/0003-water-bodies-and-surface-pass`): points 3 and 4 fit**, with these specifics, adopted here:
  - One pass, no separate kind-5 pass and no material id. `water-rivers` publishes a Slang module `river_surface.slang` with `RiverSample river_at(float3 pos_rel_camera, float footprint_m)` returning coverage, `surface_h` (ellipsoidal, terrain frame), `depth_m`, velocity, slope variance (`s_up`, `s_cross`, azimuth) and the body row id (kind 5). `water-lakes` calls it in its fragment where there is no lake body or lake coverage < 1, and shades with the river row's IOPs and slope variance. River resources bind as set 2 (set 0 lakes, set 1 atmosphere).
  - There is no `vis.depth_solid`: terrain is the only geometry, so `vis.depth` is the bed. Rivers test `surface_h` against the bed reconstructed from `vis.depth`, as lakes do.
  - Budget <= 0.15 ms inside the 0.4 ms `pass.water` confirmed (lakes measured 0.010 to 0.048 ms p50, L40S HUD).
  - `mouths()` fields `{reach, position, q_m3s, receiving body}` accepted; plumes and brackish IOPs in `water-lakes` wait for it (no placeholder mouths).
  - Points 1 (`terrain`) and 2 (`ecology`, `soil`) still need their owners' review.
- **2026-12-12, measurement for point 1 (`water-rivers`, terrain-0036 contract test, branch `terrain/0036-channel-bed`; for the terrain owner):**
  - Terrain refinement does not change channel heights measurably: the share of channel points with terrain more than 0.05 m above the water is 29.5% at the data level and 29.5% at data + 6.
  - The excess comes from the lidar data (21% of lidar-snapped centreline points, p95 0.41 m) and from coarse levels filling the trough (level 18 median +2.1 m).
  - Proposed amendment: point 1 becomes "terrain unchanged; `water-rivers` draws over terrain within a tolerance that follows terrain's level, and plants are kept out of the channel by placement (point 2)". The refinement clamp is dropped, which also removes the generation-budget risk listed under "How we would know we were wrong".
- **2026-12-12, lead decision on point 1:** accepted as revised above. Terrain is unchanged. `water-rivers` draws within a tolerance that depends on terrain's level. Plants are kept out of the channel by placement (point 2, grass-0003). Carving is rejected unless rock showing through the water appears at B4.

