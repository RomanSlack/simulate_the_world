# Budget lines side by side, 2026-12-25 (lane doc-budgets, written 00:40 MST)

**Marks.** M = measured by the perf lane on an NVIDIA L40S, exclusive lock, 1920x1080, camera still, p99 of the last 240 frames. Builds: t10 0b4e29da, t12 and t13 40c8a450, t14b 1e2b7bcb, t15 e08097b9. R = read in code or docs at 6d5471657. Nobody has timed the RTX 4070 SUPER on this build, so no line below is met or missed on the card that counts. Raw runs: pod 1, `/root/perf-out/t10, t12, t13, t14b, t15`; summed by me per frame, then p99.
**Gates.** 10.0 ms p99 for the Dive with default flags, the larger of CPU and GPU (ADR 0005, 0019). 41.7 ms p99 for `valley-walk` (ADR 0019). The Dive with every layer on is the target, not the gate. The proposed split is [ADR 0311](../decisions/0311-one-budget-table-per-band-and-profile.md).

## Findings first
1. **No table sums to a gate.** `group_budget` adds up to 19.19 ms and mixes the two profiles: `shrubs` 3.13, `trees_broadleaf`, `trees_conifer_stand` and `flowers` are Valley View lines, the rest are Dive lines. The HUD colours red or green against the same number in both.
2. **Scaled to Valley View by ADR 0019's 4.17, the lines give 53.1 ms**, or 44.0 without the passes that are off in the ten review views (terrain-micro, snow, page bake, micro-plant). The gate is 41.7. The summed table that ADR 0019 decision 3 places in the goal doc does not exist.
3. **Near conifers, near shrubs, loose rock, wetland, local weather, local light and every plant sun map have no line** (section 2). At 88 m above the summit they are 4.99 ms of 12.24 (M, p50, newest build): `shoots_sun` 2.78, `shoots` 1.80, talus and its sun map 0.39, `shrubs.near` with its sun map 0.02.
4. **The target Dive no longer fits 10 ms even on the L40S:** 12.24 p50, 12.43 p99 at 88 m (e08097b9), against 9.23 / 9.40 at 40c8a450. The growth is in shoots (0.86 to 1.80) and their sun map (1.27 to 2.78). perf (BLOCKS-MAIN, 00:34) suspects that the older run missed trees, so the plant figures at the other Dive heights, all at 40c8a450, may be too low too.
5. **The clouds split was never accepted.** ADR 0017's 3.9 ms for vegetation below 1 km depends on clouds taking 0.6 there. The clouds README still calls it proposed and the code says 1.5. Read strictly, ADR 0017's fallback of 3.0 ms is in force.

## 1. The table (ms)
| Group in the app | README | ARCHITECTURE 6 | ADR 0017 (Dive) / 0019 (Valley View) | `group_budget` | M p99 worst: Dive, all layers / ten views |
|---|---|---|---|---|---|
| `terrain` | 1.2 | generation 1.5 and culling 2.0, shared | 1.2 / 5.0 | 1.2 | 0.91 / 0.94 |
| `atmosphere` | 0.5 (target 0.4) | 0.5 | 0.5 / 2.1 | 0.5 | 0.50 / 0.21 |
| `celestial` | 0.08 | none | from headroom | 0.08 | 0.03 / 0.03 |
| `weather.air`, `weather.snowfall` | none | none | none; ADR 0110 fails above 1 | none | not measured |
| `clouds` | 1.5, below 1 km 0.6 (proposed) | 1.5 | 1.5, 0.6 below 1 km (condition) / 6.3 | 1.5 | 2.46 / 7.91 |
| `lighting.sun` | 0.80 | lighting 2.0 | 0.80 / 3.34, 1.10 proposed | 0.80 | 0.31 / 0.81 |
| `lighting.horizon` | 0.10 | in 2.0 | 0.10 / 0.42, 1.60 proposed | 0.10 | 0 with a still camera |
| lighting sky, env, reflect | 0.30, 0.05, 0.25 | in 2.0 | sky 0 in Valley View (proposed) | 0.03, stubs | stubs |
| `lighting.local` | none | in 2.0 | none | none | not measured |
| conifers: `trees_conifer_stand` | 1.0 | none | full screen T 2.75, B2 0.75 / x 4.17 | 1.0 | 2.28 / 1.74 |
| conifers: shoots, `shoots_sun` | none | none | in T; sun map in lighting's 0.80 | none | 1.82, 2.82 / 0.01 |
| `shrubs` | T 2.75, B2 0.75 | none | same / 11.5, 3.13 | 3.13 | 0.48 / 2.26 |
| `shrubs_near` | none | none | in T | none | 0.02 / 0.11 |
| `trees_broadleaf`, `.sun` | 2.0 | none | T 2.75; sun map in 0.80 | 2.0, sun none | 0.01, 0.02 / 0.35, 0.49 |
| `grass` | 2.75 | none | T 2.75 / 11.5 | 2.75 | 2.87 / 3.22 |
| `flowers` | 1.0 | none | T 2.75 | 1.0 | 0.10 / 0.26 |
| `wetland` | none | none | none | none | not in the timed flags |
| ecology | 0.25 + 0.30 | none | 0.25 + 0.30 | none | no GPU pass exists |
| all plants, one view | - | none | 3.9 below 1 km, 1.5 to 10 km, 0.3 above | none | 4.58, 4.05, 3.35 / 4.93 |
| `app.surface_resolve` | none | material 1.5 | 0.3, shared with `materials` | 0.3 | 0.65 / 0.24 |
| `materials` (and bake) | 0.3 | in 1.5 | 0.3 (ADR 0018 asks 0.8) | 0.3 (0.3) | 1.04 / 2.08 |
| `geology`, `geology.material` | 0.15, 0.20 | none | 0.15, 0.20 from headroom (Valley View) | 0.15, 0.20 | 0.22, 0.34 / 0.15, 0.23 |
| `talus` with sun map | none | none | rocks and other geometry 0.1 | none | 0.62 / 0.42 |
| `terrain_micro` | 1.5 | none | none | 1.5 | off |
| `snow_ice` | 0.15 | none | from material 1.5 | 0.15 | off / 0.37 |
| `water`, `water.waves` | 0.4 together | in material 1.5 | 0.4 | 0.4, 0.1 | 0.21 / 0.07 |
| `taa` | 0.3 | post 0.7 | 0.3 | 0.3 | off / 0.09 |
| `camera_optics` | 0.4 | post 0.7 | 0.4 | 0.4 | 0.10 / 0.10 |
| `micro_plant` | 1.0 | none | outside ADR 0017 | 1.0 | off |
| bridge, present | 0.05 (graph) | headroom 0.3 | headroom | 0.05 + 0.05 | 0.03 / 0.03 |
| **sum** | not additive | **10.0** | **10.0 below 1 km** if clouds hold 0.6 | **19.19** | |

## 2. Passes that belong to no slice (R)
- **No timing group and no line:** `trees_conifer.shoots`, `trees_conifer.shoots_sun`, `trees_broadleaf.sun`, `lighting.local`, `app.blocks`, `app.blocks_sun`, `snow_ice.bed`, `weather.snowfall`, `water_lakes.scene`, `water_lakes.environment` (0.03 M together), `terrain.bake_normals`, `app.sky_sh9_readback` (0.01 M).
- **A group, but no line:** `talus`, `shrubs_near`, `wetland` (3 passes), `weather.air` (3 passes).
- **Outside the frame graph, so in no GPU total:** the broadleaf far shadow map (`far_shadow.rs` submits on its own; its README gives 0.26 to 0.65 ms wall time per redraw, shared L40S).
- **A line, but no pass:** ecology 0.25 + 0.30, lighting sky, env and reflect 0.60. `render.cull_visbuffer` 2.0 has no pass in the app either.

## 3. Contradictions
1. `materials` and `app.surface_resolve` each take the same 0.3 ms of ADR 0017. Together they are 1.69 M p99 at 88 m.
2. Headroom is 0.30. Claimed: rock material 0.20, celestial 0.08, bridge 0.05, present 0.05, graph overhead 0.05. That is 0.43.
3. ADR 0017 leaves 1.5 ms between 1 and 10 km unassigned (generation 0.75, visibility 0.55, material 0.20), where the stand (2.28 M) and clouds (2.46 M) are at their Dive worst.
4. trees-conifer keeps 1.0 for the Dive's worst point; ADR 0017 replaced it with T. `group_budget` calls the same 1.0 a Valley View line.
5. `shrubs` 3.13 is 4.17 times the B2 target; by the same rule the near target gives 11.5, and `grass` is not scaled at all.
6. trees-broadleaf cites 3.0 ms for all plants (the fallback); grass and shrubs cite T 2.75, which belongs to 3.9.
7. ADR 0017 puts plant sun maps into `lighting.sun` 0.80. `shoots_sun` alone is 2.82 M.
8. Snow takes 0.15 from a material line that ADR 0017 had already given out in full.
9. geology README and `group_budget` call ADR 0017 amendment 1 proposed; it was accepted 2026-12-12.
10. ARCHITECTURE 6 says each pass has a line in `bench/budgets.toml`. That file does not exist. The vegetation row ADR 0017 asked for is missing too.
11. BLOCKS-MAIN calls the all-layers Dive "the 10 ms gate"; LEAD5-AGENTS (00:08) and budget.md call it the target. It converts to the 4070 SUPER with 1.5; budget.md uses 1.5 to 2.45 by kind of pass, from measured pairs.

## 4. READMEs whose timings were older than tonight's merges
Every layer below had only numbers from 2026-12-10 to 13, from shared runs, or none. I added one dated line of M values, each with its commit, to: atmosphere, camera-optics, celestial, clouds, flowers, geology, grass, lighting-gi, materials, render-core, shrubs, snow-ice, terrain, terrain-micro, trees-broadleaf, trees-conifer, water-lakes. Old numbers stay as history. Wording errors (4, 6, 9 above) are left to the owners.
Still without an exclusive time: wetland, weather, micro-plant, `terrain_micro.detail` on this build, `lighting.local`, rivers, and everything sky train S6 changed.

## 5. Proposed split (lines for the RTX 4070 SUPER, not measurements)
| Line | Dive above 10 km | Dive 10 to 1 km | Dive below 1 km | Valley View |
|---|---|---|---|---|
| terrain | 0.80 | 1.00 | 1.20 | 2.5 |
| sky and air | 1.00 | 0.80 | 0.50 | 1.5 |
| clouds | 3.00 | 2.50 | 0.60 | 12.0 |
| lighting, with all sun maps | 0.80 | 1.20 | 2.00 | 6.0 |
| vegetation | 0.30 | 2.50 | 3.90 | 11.0 |
| ground and water | 1.20 | 1.20 | 1.00 | 4.5 |
| post | 0.55 | 0.55 | 0.55 | 0.7 |
| glue | 0.10 | 0.10 | 0.10 | 0.2 |
| headroom | 2.25 | 0.15 | 0.15 | 3.3 |
| **sum** | **10.00** | **10.00** | **10.00** | **41.7** |

M p99 against the lines, worst pose per band (left to right: 40c8a450, 40c8a450, the higher of e08097b9 at 88 m and 40c8a450 at the summit; Valley View over all timed runs):
| Line | above 10 km | 10 to 1 km | below 1 km | Valley View |
|---|---|---|---|---|
| terrain | 0.29 | 0.38 | 0.91 | 0.94 |
| sky and air | 0.52 | 0.53 | 0.25 | 0.25 |
| clouds | 2.20 | 2.46 | **0.88** | 7.91 |
| lighting | 0.32 | 0.20 | **3.06** | about 1.0 |
| vegetation | **3.35** | **4.05** | **4.58** | 4.93 |
| ground and water | 0.67 | 1.20 | **2.69** | 2.36 |
Bold: over the line already on the L40S, which is the faster card. So below 1 km four lines must come down, by excess on the L40S: ground and water 1.7 ms, lighting 1.1 (all of it `shoots_sun`), vegetation 0.7, clouds 0.3. Above 10 km the grass change in swarm/int-perf-night2 (ready, not merged) takes vegetation from 1.96 to 0.67 at 31 km (M p99, base 1e2b7bcb).
