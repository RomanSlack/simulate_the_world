# ADR 0012: Plant placement is split three ways: procgen-core owns the mechanism, ecology places every discrete plant by growth-form class, plant layers own geometry and their own fields

**Status:** Accepted (2026-12-11, claude-lead under standing delegation). Lead answers to the open questions: (1) dense post-disturbance regrowth gets its own seedling placement class at a finer level, keyed to the disturbance event, instead of 16 candidates for every tree cell; (2) airglow is owned by `celestial` (emission sources), `atmosphere` only attenuates and scatters it; (3) S13's multi-level blade placement as a `procgen-core` mode is deferred until S13 reports measured cost; (4) the ecology cover metric is crown-outline cover (LANDFIRE CC definition), while far-field bakes and prefiltering (ADR 0010) compare gap fraction (opacity).
**Date:** 2026-12-11
**Number note:** 0010 is taken (appearance prefiltering) and 0011 is in flight (lighting frame order, `lighting-gi-0006`). This ADR takes **0012**, and ADR 0013 (observer contract) is written in the same branch. If another branch also uses 0012, the later merge renumbers.
**Affects:** `procgen-core` (layer id table, wording of the band table and ADR 0006 point 6), `ecology` (owner of discrete plant placement), `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers` (consumers; field placement for grass and parts), `world-state` (event and bookmark examples), `terrain`, `clouds`, `lighting-gi` (their existing ad hoc layer ids move into the table). Amends the wording of ADR 0006 point 6 (below). Task `ecology-0002`.

## Context

Two specs disagree about who creates individual plants:

- `procgen-core`'s band table, ADR 0006 point 6 ("a specific tree is `ObjectKey { cell: its placement cell at the layer's fixed placement level, layer, ... }`") and `world-state`'s worked examples (`"layer": "trees-conifer"`, placement level 20) assume **each plant layer places its own instances**.
- `ecology`'s spec ("Community state and placement", open question 1) proposes that **ecology places all discrete plants by lifeform class** (`ecology.tree` at level 22, `ecology.shrub` at 24, `ecology.clump` at 26, 4 candidates each), with the plant layers drawing them.

The lead's position: procgen-core owns the mechanism (deterministic placement from integer hashing), ecology owns the decision (which community, density, species), plant layers own the geometry. Grass, shrubs, trees-broadleaf and flowers have no spec yet, so this is the cheapest moment to decide: after their specs and goldens exist, every change of key space is a `placement_version` bump that orphans bookmarks and events (procgen-core Seeds).

### What forces the choice (numbers)

1. **Cover cannot be split between independent placers.** Ecology's cover contract (`ecology/aggregate_cover_err` <= 1 percentage point) uses the Boolean model C = 1 - exp(-lambda E[A]). Two layers that each place trees independently at a target of 30% cover overlap: combined cover is 1 - 0.7^2 = 51%, not 60%. Each layer would have to know the other's candidates to correct for it.
2. **Cross-lifeform exclusion is a dependency between placers.** A shrub candidate inside a tree's stem radius must be rejected. If trees-conifer, trees-broadleaf and shrubs place separately, shrubs must recompute both tree layers' candidates (3 x 3 neighbourhood each), and grass must recompute all three. With one placer the order (tree, shrub, clump) is internal to one pass.
3. **Mixed stands cross layer boundaries.** Wasatch montane forest is aspen with Douglas fir and white fir in succession (ecology table, montane row). If keys are per plant layer, a species change (succession class change, a species-table fix, the time slider) moves a plant from the trees-broadleaf key space to the trees-conifer key space: a different `ObjectKey`, so every bookmark and world-state event on it is orphaned.
4. **The spikes already built the split.** S14 (`spikes/s14-shrubland`, branch of agent `ac0b8459`, read only) places every plant with procgen-core's `candidate` and `survives_q` as `ObjectKey`s of a placeholder `ecology.shrub` class (id 40) at level 24, Gambel oak **clones** as a level-18 class (one candidate per 34 m cell, p = 0.35, mean spacing about 58 m; Chalmers et al. 2015 measure clumps 28 to 107 m apart), and seeds morphology with a separate `shrubs` id (41). S12 (`spikes/s12-forest`, agent `a936e040`) uses per-cell integer-hash placement on 2.5 m cells with survival 0.78 (1,248 stems/ha) as a stand-in for level-22 `ecology.tree` keys. S13 (`spikes/s13-meadow`, agent `a885fe45`) places grass blades with **its own nested multi-level key** (pruning level k, level-k cell, slot), not with procgen-core's single-level placement. None of the three READMEs has results yet (`RESULTS_PLACEHOLDER`), so no measured cost of any split exists; this ADR rests on their designs, not their numbers.
5. **Layer ids are already being invented ad hoc.** In the worktrees today: `terrain` 3 (`layers/terrain/src/height.rs`), `clouds` 19, `lighting-gi` 0x4c47, S14 40 and 41. There is no table (world-state open question 4), so a collision is a matter of time, and a collision silently correlates two layers' randomness.

## Decision

### 1. Mechanism: procgen-core

procgen-core owns everything that makes placement deterministic and refinement-stable: `candidate`, `candidates`, stratified integer jitter, `survives_q`, `lod_weight`, `neighborhood`, `objects_in_node`, `placement_version`, and the **workspace layer id table** (point 5). It makes no density, species or exclusion decisions.

### 2. Decision: ecology places every discrete plant, by growth-form class

- Every plant that ecology's statistics count individually is an instance of an **ecology placement class**, and `ObjectKey.layer` is the class id, never a plant layer id: `ecology.tree` (level 22, 2.2 m), `ecology.shrub` (level 24, 0.55 m), `ecology.clump` (level 26, 0.14 m), as in the ecology spec, plus **`ecology.clone`** (level 18, 35 m; S14) for clonal genets (aspen, Gambel oak, willow thickets). A ramet of a clone is an instance of the tree or shrub class whose existence is conditioned on lying inside a clone footprint, and it carries its genet's key so that ramets of one clone share phenology (aspen clones leaf out and turn colour as units: Mitton and Grant 1996, *BioScience* 46: 25-31).
- **Class membership follows the species' growth form, never the plant's current height.** The ecology spec's height thresholds ("trees and saplings above 1.4 m", "shrubs above 0.3 m") would move a growing sapling from `ecology.shrub` to `ecology.tree` when it crosses 1.4 m: a new key, under the time slider or a succession step. With growth-form classes a subalpine fir is an `ecology.tree` instance from seedling to snag, and krummholz at Twin Peaks (1 to 2 m fir) is a tree with a krummholz form.
- Species, age, target height, crown radius and the drawing layer (`renderer`) are **attributes** of the instance, drawn from ecology's integer tables with the **placement** seed (a second stream, so a `generator_version[ecology]` bump never changes them). A species-table change changes attributes but moves no key; it is still a world change that re-records goldens.
- Ecology runs one placement pass per frame for all classes, in the order clone, tree, shrub, clump, with exclusion by stem radius against earlier classes (ecology spec rule 4).

### 3. Geometry: plant layers

- Plant layers consume `PlantInstance` streams filtered by `renderer`, honour the instance's targets (crown projected area within 5%, `ecology/crown_area_contract_err`), and seed all morphology with `seed4(object words, <own layer id>, stream)`. They never create, remove or move a discrete plant.
- **Fields and parts stay with the plant layer.** Content that ecology does not count individually is placed by the plant layer itself with procgen-core's mechanism under its **own** layer id and its own `placement_version`, from ecology's fields: mat-forming turf and tillers, grass blades (S13), and parts of an instance (needles, leaves, branches) as `PartKey`s. Field content thins under ecology's instances by reading their crowns, never the other way round.

### 4. Integer survival: no `survives_q32`

The task asked for `survives_q32(seed, threshold_u32)`. It is **not needed**: procgen-core already has `survives_q(s, t24)` = `(s >> 8) < t24`, integer and bit-identical on both measured devices (procgen-core `placement_cpu_gpu_mismatch` 0). Its resolution is 2^-24 = 6.0 x 10^-8 in per-candidate probability. For `ecology.tree` (4 candidates per 4.83 m^2 cell, p = density x 1.21 m^2) the quantization stays under 1% of p down to 0.05 trees per ha, and the deterministic rounding biases the expected count by at most 6 x 10^-8 per candidate (0.06 plants per 10^6 candidates). Switching to a 32-bit form later would change which candidates survive, a `placement_version` bump, so the 24-bit form is fixed now.

Two integer hazards that *are* real, recorded here:

- **Density floor.** Ecology's draft contract stores `class_density_q16` as plants per m^2 in Q16: the smallest non-zero value is 1/65,536 per m^2 = **0.15 plants per ha**, so an isolated limber pine at 1 per ha carries a 15% quantization error. Ecology publishes instead the per-candidate integer threshold `t24` per placement cell (or density in a per-class unit fine enough to keep it under 1%).
- **Float cell area.** p = density x cell area / 2^k, and cell areas come from `planet-shape` in float (they vary 2.09x across a face). A float area can change `t24` by 1 between CPU and GPU, which flips survival. `t24` must be computed in integers from integer page values: the pipeline stores expected plants per cell at the page level (18 to 21, already area-weighted), and a child takes exactly one quarter per level (child areas inside one parent differ by order 10^-7 relative at these sizes, so the error is far below the 1 percentage point cover tolerance).

### 5. Layer id table (owner: procgen-core)

**Superseded on ids by [ADR 0015](0015-layer-id-table.md)** (2026-12-11, `procgen-core-0010`): one id per layer from the provisional table (`terrain` = 9, `clouds` = 19, `lighting-gi` = 21), no ranges and no kept ad hoc values; ownership by procgen-core stands.

`stw-procgen-core` publishes `layer_ids`: a `const` table of (name, u16) pairs, with a test that names and ids are unique and that no id is ever reused or renumbered (a renumbered id changes that layer's seeds, so it is a world change). Ids already in use keep their value where they do not collide, since changing them re-rolls content that goldens may already hold. Proposed initial ranges and entries:

| Range | Use | Entries needed by this ADR |
|---|---|---|
| 0x0001 to 0x00FF | runtime layers (generator seeds) | keep `terrain` = 3, `clouds` = 19; assign `ecology`, `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers` (appearance seeds and, for `grass` and `flowers`, field placement) |
| 0x0100 to 0x01FF | ecology placement classes (`ObjectKey.layer`) | `ecology.tree`, `ecology.shrub`, `ecology.clump`, `ecology.clone` |
| 0x4000 to 0x7FFF | non-placement hash domains | keep `lighting-gi` = 0x4C47 |

S14's 40 and 41 are spike placeholders and move to the table. The world-state JSON form keeps names (`"layer": "ecology.tree"`); the table maps names to ids.

### 6. Amendment to ADR 0006 point 6 (proposed with this ADR)

"a specific tree is `ObjectKey { cell: its placement cell at the layer's fixed placement level, layer, index }`" becomes "a specific object is `ObjectKey { cell: its placement cell at its placement class's fixed level, layer: the class id from procgen-core's layer table, index }`. Discrete plants use ecology's placement classes (ADR 0012); other layers place under their own id."

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| **Each plant layer places its own instances** (procgen-core band table, world-state examples) | Cover overlap between independent placers (two 30% layers give 51%); exclusion needs every layer to recompute every earlier layer's candidates; a species change moves a plant between key spaces, orphaning events; four copies of the density inversion and realized-page logic. Its one advantage, no dependency of plant layers on ecology, is bought back by a stub (Consequences) |
| **Keys per species** (`ObjectKey.layer` = species id) | Same orphaning on any species change, and hundreds of ids. Species is an attribute, not an identity |
| **Classes by current height** (ecology draft) | A sapling crossing 1.4 m changes class, so its key changes under the time slider and succession. Growth form is stable for the plant's life |
| **One central placement registry in procgen-core** where plant layers register density rules (Horizon Zero Dawn style, research 02 section 4) | Moves the decision into the mechanism layer: procgen-core would read ecology's fields and species tables, breaking its "no runtime data" contract. Equivalent output to this ADR with the ownership in the wrong place |
| **Ecology places fields too** (grass blades, tillers as ecology instances) | 10^3 blades per m^2 (procgen-core estimate, UNVERIFIED) is 4 orders above `ecology.clump`'s 213 per m^2; blade identity, pruning and wind belong to `grass`. S13 already needed its own nested multi-level key scheme for blades, which is mechanism, not ecology decision |

## Consequences

- **procgen-core:** add `layer_ids` (point 5) and its uniqueness test; reword the band table (B2 to B4: "placement class" instead of "that layer's fixed placement level"); reserve `index >= 2^31` for spawned objects in its contract (world-state section 8 rule 3; not in procgen-core's README or code as of this ADR). Consider S13's nested multi-level slots as a second placement mode for dense fields: it is a candidate answer to procgen-core open question 11 (coarse views enumerate 4^(P - L) cells) because coarse levels own their own slots. Not decided here.
- **ecology:** classes by growth form; add `ecology.clone` and a genet reference in `PlantInstance` (the `flags` word has room, or recomputation from the level-18 neighbourhood); publish `t24` per placement cell instead of Q16 densities; species and ages from placement-seed streams; publish the local gap direction trees-conifer asked for (its open question 4), because only the placer has the neighbourhood. Ship a **stub instance generator** (procgen-core placement plus constant per-community tables) early, so plant layers are not blocked on ecology's data pipeline.
- **world-state:** examples change from `"layer": "trees-conifer"` at level 20 to `"layer": "ecology.tree"` at level 22; suppression footprints (`clear_mm`) list classes, not plant layers; spawned trees are `ecology.tree` instances with `index >= 2^31` and a species attribute. Open question 4 (layer table) is answered by point 5.
- **trees-conifer:** already consistent (consumes `ecology.tree`, seeds appearance with its own id). Its `Sim` events target class keys.
- **trees-broadleaf, shrubs, grass, flowers (specs not yet written):** consume instances by `renderer`; `grass` and `flowers` own their field placement and its `placement_version`; aspen ramets reference their clone.
- **Cost moved to ecology:** one placement pass over four classes. Exclusion is the expensive part: done naively, a clump candidate recomputes 36 tree and 36 shrub candidates (3 x 3 cells x 4). At procgen-core's measured 0.0076 ns of aggregate GPU time per `seed4` (1.3 x 10^11 per second), 10^6 new candidates per frame x 40 seeds is about **0.30 ms**, over ecology's 0.25 ms placement line by itself. Tiled by workgroup (one level-22 tree neighbourhood per group, earlier classes computed once into shared memory) it is about 4 seeds per candidate, about 0.03 ms. The tiling is required, not optional.
- **Cover means crown-outline cover.** Ecology's Boolean inversion counts crown outlines; the opacity inside a crown is the plant layer's (`porosity_q16`). S5b's fir crowns have an internal gap fraction of 0.6 against 0.28 to 0.42 in photos (trees-conifer log): at 0.6, a stand at 40% crown cover is only 16% opaque from nadir. `ecology/cover_err_pp` must compare like with like (LANDFIRE EVC is crown cover), and the far-field bake must use the plant layer's real porosity (ADR 0010 rule 2).

## How we would know we were wrong

- `perf/ecology_ms_p99` for placement exceeds 0.25 ms on `stress-1000mph-100m` with tiled exclusion, while per-layer placement of the same content measures cheaper.
- `ecology/aggregate_cover_err` cannot reach 1 percentage point because one class pools species of very different crown sizes (the inversion uses E[A] over the class), while per-species placement would pass. Test case: aspen ramets with conifers in `ecology.tree`.
- Two or more plant-layer specs in M2 need placement inputs ecology does not hold (for example spacing driven by a stand growth simulation), each forcing a contract change.
- Dense regeneration cannot be expressed: `ecology.tree` at 4 candidates per 2.2 m cell caps density at 8,300 per ha, and post-disturbance aspen suckering or conifer seedling densities above that (order 10^4 to 10^5 per ha, UNVERIFIED) are visible at B4. Remedy before the first golden: 16 candidates (33,000 per ha, 4x the candidate cost) or seedlings below about 0.3 m as a field owned by the understory layers. **Decide before any `ecology.tree` golden is recorded**, since either is a placement change.
- `ecology/placement_moves` > 0 on a time-slider path (a plant changes key while growing): growth-form classes are supposed to make this 0 by construction.
