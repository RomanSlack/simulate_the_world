# ADR 0311: One budget table that sums to the gate, per band and per profile

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** every layer with a GPU pass, `apps/stw` (`group_budget`), `bench`, ARCHITECTURE.md section 6. Changes ADR 0017 (Decision 1's envelopes, Amendment 1's line) and ADR 0019 (decision 3's factor 4.17, Amendment 1's lines) if accepted.

## Context

The frame has two gates: 10.0 ms p99 for the Dive and 41.7 ms p99 for Valley View. The lines under them are written in four places that disagree ([budget-lines-2026-12-25](../research/budget-lines-2026-12-25.md)):

- `group_budget`, which the HUD and the bench read, adds up to 19.19 ms and mixes Dive and Valley View numbers.
- ADR 0019's factor of 4.17 turns the lines into 53.1 ms, 44.0 without the passes the review views leave off.
- Near conifers, near shrubs, loose rock, wetland, local weather, local light and all plant sun maps have no line. On the L40S (exclusive, camera still, build hd10) those of them that ran took 4.99 of 12.24 ms at 88 m above the summit.
- ADR 0017's 3.9 ms for vegetation needs clouds at 0.6 ms below 1 km. That split was never accepted.
- Headroom of 0.30 ms carries claims of 0.43.

The RTX 4070 SUPER has not been timed on this build. The numbers below are limits to aim at, chosen to add up. They do not say that a layer meets them.

## Decision

1. **Nine lines, one table.** Every GPU pass belongs to exactly one line. p99, 1920x1080, RTX 4070 SUPER, ms:

| Line | Passes | Dive above 10 km | Dive 10 to 1 km | Dive below 1 km | Valley View |
|---|---|---|---|---|---|
| terrain | `terrain.*` | 0.80 | 1.00 | 1.20 | 2.5 |
| sky and air | `atmosphere.*`, `celestial.*`, `weather.*` | 1.00 | 0.80 | 0.50 | 1.5 |
| clouds | `clouds.*` | 3.00 | 2.50 | 0.60 | 12.0 |
| lighting | `lighting.*`, `app.horizon_pages`, every sun map | 0.80 | 1.20 | 2.00 | 6.0 |
| vegetation | conifer stand and shoots, broadleaf, shrubs, grass, flowers, wetland, ecology | 0.30 | 2.50 | 3.90 | 11.0 |
| ground and water | `app.surface_resolve`, `materials.*`, `geology.*`, `terrain_micro.*` with talus, `app.blocks`, `snow_ice.*`, `water*` | 1.20 | 1.20 | 1.00 | 4.5 |
| post | `render.taau`, `camera_optics.*` | 0.55 | 0.55 | 0.55 | 0.7 |
| glue | bridge, present, readbacks, stubs, timestamps | 0.10 | 0.10 | 0.10 | 0.2 |
| headroom | nobody's | 2.25 | 0.15 | 0.15 | 3.3 |
| **sum** | | **10.00** | **10.00** | **10.00** | **41.7** |

2. **Lighting is split inside its line.** Sun maps are the passes that draw casters: `trees_conifer.shoots_sun`, `trees_broadleaf.sun`, `shrubs.near_sun`, `terrain_micro.talus_sun`, `app.blocks_sun`, and the broadleaf far shadow map, which must move into the frame graph to be counted.

| Part | Dive below 1 km | Dive 10 to 1 km | Dive above 10 km | Valley View |
|---|---|---|---|---|
| `lighting.sun` | 0.80 | 0.80 | 0.60 | 1.7 |
| `lighting.horizon` | 0.10 | 0.10 | 0.10 | 2.6 |
| `lighting.local` | 0.30 | 0.20 | 0 | 0.5 |
| sun maps | 0.80 | 0.10 | 0.10 | 1.2 |

   The 0.80 ms for sun maps is what lighting's README holds for reflections 0.25, environment 0.05, probes 0.30 and margin 0.20. `lighting.local` takes the 0.30 of `lighting.sky`, whose job it does. A reflection pass, when built, is paid from ground and water.

3. **Inside vegetation ADR 0017's rule stays:** the envelope is gated, and a single type that fills the view may use the envelope minus the fixed caps of the others. With six types (conifers, broadleaf, shrubs, grass, flowers, wetland) and caps of 0.05 ms from 10 to 1 km, 0.15 below 1 km and 0.63 in Valley View, that is 2.25, 3.15 and 7.85 ms. Ecology's 0.55 has no GPU pass today and is in the envelope until it does.
4. **Inside ground and water** a pixel is rock, soil, snow or water, so the line is shared and only the sum is gated.
5. **A pass without a line fails the bench,** and so does a table that does not sum to its gate. `group_budget` takes the band and the profile.
6. **`micro_plant` stays outside,** as ADR 0017 does for the hero organ: it draws only in the blade zoom scene.
7. **Order of work.** First time both gate paths on the RTX 4070 SUPER with the exclusive lock, then accept or change the numbers. Until then the accepted lines of ADR 0017 and 0019 stay in force.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep the lines and multiply by 4.17 for Valley View | Gives 53.1 ms. Costs do not scale together: clouds reach 7.91 ms p99 on the L40S in the snow view, post stays at 0.19 |
| Scale tonight's L40S shares down to 10.0 | Rewards whoever is over today, and the shares change with every merge (vegetation at 31 km fell from 1.96 to 0.67 ms with one change) |
| One line per pass, about 60 | Cannot be additive: grass, forest and shrubs do not fill the same pixels (ADR 0017) |
| Fallback of ADR 0017: clouds 1.5, vegetation 3.0 below 1 km | Clouds measured 0.88 ms p99 at 88 m and 0.57 at the summit on the L40S, plants 4.58. The time is needed by the plants |
| Raise the Dive gate | The owner's decision, not a budget table's |

## Consequences

- The HUD and the bench can show the truth: one number per line, per band, that adds up.
- Below 1 km with every layer on, four lines are over on the L40S already: ground and water (2.69 against 1.00), lighting (3.06 against 2.00, from `shoots_sun` 2.82), vegetation (4.58 against 3.90), clouds (0.88 against 0.60). The table does not make the target reachable, it shows where the work is.
- Post gives up 0.15 ms below its old 0.70. Camera-optics keeps 0.25 for what is built (0.10 p99 on the L40S). Convolution glare and depth of field (0.23 together) need headroom when they come.
- Sky and air pays for local weather and light shafts, neither timed yet.
- To build (no code in this change): the band and profile in `group_budget`, groups for the passes listed in the research page, the far shadow map as a graph pass, the vegetation row in ARCHITECTURE section 6, `bench/budgets.toml` or the removal of its mentions.

## How we would know we were wrong

- The 4070 SUPER times a line at more than twice its limit after its known savings are in: the split is wrong, not only the layer.
- The horizon pages in a turning Valley View stay under 1 ms: 2.6 is too much and goes to clouds or plants.
- Frames on `valley-walk` pass 41.7 ms while most lines are red, or fail while all are green: the lines do not peak together as assumed, or a cost sits outside the frame graph.
