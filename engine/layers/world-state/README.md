# Layer: World state (`world-state`)

**Maturity:** M1 (Specced), with headless code: crate `stw-world-state` (schema, address index, replay engine, cache, worker pool; `world-state-0002` to `0004`; manifests, overlay merge and `stw world check`, `world-state-0006`) and Two Trees slice 1 (`bench/worlds/two-trees/`, replayed by `trees-conifer/growth@1`, `world-state-0005`). Not in the engine yet. Spike S5 ([spikes/s5-tree-growth/README.md](../../spikes/s5-tree-growth/README.md)) measured the first replayable simulation.
**Bands:** all (B0-B6). Changes can target a region seen from orbit or one limb of one tree.
**Depends on:** `procgen-core` (keys, `seed4`, `generator_version`), `core-coords` (`SimTime`), `planet-shape` (anchor positions to ECEF for bookmarks). Each simulation's code lives in its owning layer (`trees-conifer`, `terrain`, ...) and registers through this layer's `Sim` trait.
**Depended on by:** every generator that accepts `events` (ADR 0002 point 3 as amended by ADR 0006), `streaming` (per-node event flags and state handles, prefetch), `flight-camera` (bookmarks, `flight-camera-0010` fly-to), `bench` (replay determinism test), `time-slider` (state at a chosen `SimTime`).

## Purpose

`world-state` makes the world able to **change and remember**. It implements [ADR 0007](../../docs/decisions/0007-world-state-change-layer.md): the base world stays a pure function of (key, seed, data); every change is an event in an append-only log keyed by address; the state at an address is rebuilt by replaying its events through versioned deterministic simulations, and the results are cached. This layer owns the event schema, log and world-manifest files, merging of logs from several contributors, the replay engine and its scheduler, the materialization cache, the address index that tells generators "this node has events", bookmarks, and the bench replay test.

It is **not** responsible for: the simulations themselves (growth belongs to `trees-conifer`, erosion to `terrain`; this layer defines the `Sim` contract they implement), turning replayed state into geometry (the owning layer's generator, per ARCHITECTURE section 6b), GPU residency and upload (`streaming`), camera paths (`flight-camera`), or content that is a pure function of (key, data, time). An expensive but pure generator (for example a layer that decides every tree near the camera is grown by simulation from its key alone) is procedural content, cached by `streaming`, not world state.

## What reality looks like

For this layer "reality" is how much the natural world changes, how much there is to remember, and what a change costs to recompute.

- **How many objects could change.** Earth has about 3.04 x 10^12 trees (Crowther et al. 2015, *Nature* 525: 201-205). ADR 0007 says "hundreds of billions"; the correct figure is 10x larger, which only strengthens its argument. Land area is 1.49 x 10^8 km^2; forest covers 4.06 x 10^9 ha, 31% of land (FAO, *Global Forest Resources Assessment 2020*). Subalpine stands hold of the order of 500 to 2,000 stems per ha, so 5 x 10^4 to 2 x 10^5 per km^2 (UNVERIFIED order of magnitude; `trees-conifer` and `ecology` will measure it from data).
- **What one grown tree weighs (S5, measured).** An 80-year open-grown subalpine fir (*Abies lasiocarpa*), 14.2 m tall, DBH 29.6 cm, crown radius 3.3 m: **103,043 branch segments**, **2.47 MB raw** (24 B per segment), 1.36 MB zstd -19; compact lossy render format (0.1 mm) 1.25 MB, **0.59 MB** zstd -19. No needles, bark or cones (needles must be generated from shoots at render time, never stored). Storing geometry for every tree would be 3.04 x 10^12 x 2.47 MB = 7.5 EB.
- **What the event that reproduces it weighs (S5, measured).** **140 B JSON, 78 B binary.** A 5x5 stand with shared light: 715 B JSON, 462 B binary. The event is about 7,500 times smaller than the compressed geometry.
- **What replay costs (S5, measured on the reference i7-11700 at load average 19 to 27; earlier runs at load 30 to 33 were up to 40% slower).** One tree to 80 years: **0.39 s on one core**; 16 threads do not help (0.44 s) because each simulated year is 1 to 13 ms of sequential passes. One year at age 80 costs 13 ms. A 5x5 stand at 2.5 m spacing to 80 years: **5.2 s on 1 thread, 2.2 s on 16** (0.21 s per tree; competition shrinks each tree to a median 39k segments). Rebuilding one tree of the stand needs the whole stand: 6 to 15 times a lone tree.
- **Replay exactness (S5, measured).** Identical BLAKE3 over every node and bud when replayed twice from the decoded event and on 1, 2, 7 and 16 threads. The design that made it exact: randomness only from `hash(tree, year, bud id)`; light, vigour and positions as integers (positions in integer micrometres); directions in f64 using only + - * / sqrt and an own Taylor sin/cos of an integer binary angle (no platform libm); integer atomic adds for shared fields (commutative, so thread order does not matter). Not yet tested: a second machine, aarch64, a GPU port.
- **The float-feedback problem (S5).** The light that decides bud fate depends on where shoots are, and shoot positions come from float directions. In any iterated simulation, continuous state feeds back into discrete decisions. A tolerance like `procgen-core`'s 1e-6 for continuous fields does not bound divergence here: one flipped bud changes the tree. So replayable simulations need their **whole state** bit-exact, not only their discrete decisions (amendment A3 below).
- **How fast landscapes change.** Long-term erosion rates from cosmogenic 10Be average about 12 m per million years on outcrops and 218 m per million years in drainage basins (Portenga and Bierman 2011, *GSA Today* 21(8); recheck before use). 100 years of erosion is therefore 1 to 20 mm on average, invisible. Visible century-scale change is episodic: gully incision, debris flows, rockfall, treefall, fire. A region event for "100 years of erosion" is mostly useful for those episodes.
- **What lockstep games learned.** Deterministic replay of inputs (not state) is how RTS games synchronise thousands of units over slow links, and desyncs from platform float differences were their main failure (Bettner and Terrano 2001, "1500 Archers on a 28.8: Network Programming in Age of Empires and Beyond", GDC). Event sourcing in software (Fowler 2005, "Event Sourcing") has the same shape: an append-only log of inputs, state as a cached fold over it, snapshots for long histories.

## Representation per scale band

World state has no geometry of its own. Per band it decides what a changed object or region looks like and which representation of a change must be ready.

| Band | What a change looks like here | Source | Handoff to next band |
|---|---|---|---|
| B0 | Region events change a coarse cell's aggregate (mean height delta, canopy cover) only through published `Summary` records | `Summary` of descendant states, folded up by area weight | Same summaries at finer levels |
| B1 | Grown stands and eroded regions appear as changed material statistics (canopy height, cover, albedo) | Region and stand `Summary`s | At B2, per-object summaries take over |
| B2 | A grown tree is an impostor or aggregate driven by its object `Summary` (height, crown radius, crown base, leaf area) instead of the recipe's statistics. A 14 m tree is 4.4 px tall at 3 km, 1.3 px at 10 km (935 px per radian at 1080p) | Object `Summary` (in the cache, or the event's `expect.summary` before replay finishes) | Full state must be resident by `d_full` = 1.5 km (8.7 px tall), where per-tree meshes cross-fade in |
| B3 | Per-tree geometry generated from the replayed state (branch graph) by the owning layer | Materialized state in the GPU pool | Same state; finer clusters |
| B4 | Same state at full branch resolution; region events supply terrain height deltas at their stored resolution (example: level 24, 0.5 m) | State; region delta field | Hero promotion: the approached limb keeps its `PartKey` |
| B5 | Limb-level events (break, scar) address `PartKey`s; bark and needles are generated from the state's shoots by the owning layer | State plus owning layer's generators | Part-surface lattices as in `procgen-core` |
| B6 | Nothing stored; cells are generated from the part key | Procedural | Terminal |

## Event model (normative)

### 1. Records, not geometry

An event records the **inputs** of a change: which address, when in world time, which simulation at which version, its parameters, and the inputs it read from the rest of the world. It never records outputs, except the explicit `snapshot` escape hatch (section 7).

### 2. Schema `stw.event/1`

One JSON object per line. Canonical form is RFC 8785 (JSON Canonicalization Scheme). **No floating-point numbers anywhere in an event**: lengths in integer mm or um, angles in binary angle units (u32, 2^32 = one turn, as S5 uses), fractions in Q16 (65536 = 1). Integers that can exceed 2^53 (u64, i64: `SimTime`, `PartKey.path`, finest-unit coordinates as u64) are decimal strings, so that JavaScript and Python tooling cannot round them. u32 and smaller are JSON numbers.

| Field | Type | Meaning |
|---|---|---|
| `schema` | `"stw.event/1"` | |
| `id` | `"b3:" + 64 hex` | BLAKE3-256 of the canonical JSON of the event with `id`, `sig` and `expect` removed. Content address: identical events from two contributors have the same id |
| `target` | one of `{"cell": K}`, `{"region": {"cells": [K, ...]}}`, `{"object": O}`, `{"objects": [O, ...]}`, `{"part": P}` | Address per ADR 0006. `K` = `[face, level, i, j]`; `O` = `{"cell": K, "layer": "<layer id>", "index": n}`; `P` = `{"object": O, "path": "<u64>", "surf_level": n, "u": n, "v": n}`. Layer names map to the u16 layer id through the workspace layer table |
| `t` | `"<i64>"` | World time the event starts, `SimTime` ticks (microseconds since J2000.0 TT, `core-coords`) |
| `kind` | string | `grow`, `grow-stand`, `break-limb`, `fell`, `remove`, `spawn`, `erode`, `snapshot` for M2; each simulation declares which kinds it accepts |
| `sim` | `"<layer>/<name>@<N>"` | Simulation and version (section 5) |
| `params` | object | Simulation parameters, validated against the simulation's schema and bounds |
| `inputs` | object | `{"mode": "hermetic", ...captured inputs}` or `{"mode": "live", "reads": [layer ids], "halo_cells": n}` (section 3) |
| `after` | array of ids | Causal parents: the latest events on the same target that the author saw. Empty = authored against the base world |
| `author` | string | Contributor id (a public-key fingerprint once signing exists) |
| `expect` | object, optional | `{"state": "b3:...", "summary": {...}}` computed on the author's machine. Non-authoritative: replay must reproduce it, and a mismatch is a determinism bug report, not a silent override |
| `sig` | string, optional | Signature over `id` (later; see Open questions) |

### 3. Hermetic and live inputs

ADR 0007 point 4 promises that saved worlds never silently change. That is false as written, because a simulation also reads the **base world** (ground slope, neighbouring recipe trees, soil), and base generators and data change every time an agent climbs a layer (`generator_version` bumps, new lidar). Two modes fix this:

- **`hermetic`** (default for objects): the event carries everything the simulation reads from other layers, captured when it was authored: the anchor position in finest units, ground slope and aspect, elevation, climate class, and neighbours as a compact parametric list. Replay depends only on (event, simulation version). The owning layer's generator re-seats the result on the current terrain surface at render time (lateral anchor fixed, height from terrain). If the base world drifts far from what was captured (a new base tree now stands inside the grown crown), the metric `world-state.env_drift` counts it and a `rebase` tool re-authors the event explicitly, producing a new event and a diff.
- **`live`** (default for regional processes such as erosion): the simulation reads the current base world for the layers listed in `reads`. The generator versions of those layers, `world_seed` and the data build id enter the state id (section 6), so a base change re-runs the simulation instead of silently reusing a stale cache. The result changes when the base improves, which is the intent for regional processes: "this valley had 100 years of erosion" should follow better terrain data.

### 4. Replay order: world time, with processes

Log order is not replay order. ADR 0007's own examples show why: `break-limb` at year 52 of an 80-year `grow` must happen *during* growth, and the tree must regrow differently afterwards. So:

- `grow` and `erode` are **processes** over [t, t + years]; `break-limb`, `fell`, `remove`, `spawn` are **instantaneous** at t.
- Replay of one target sorts its events by (`t`, topological rank in the whole world's `after` graph, `id`), then calls the simulation's `advance(state, to: t)` between events and `apply(state, event)` at each. State at world time T is the fold over events with t <= T, advanced to T, so `time-slider` can show any age of a grown tree.
- An event whose precondition fails at replay (limb 17 does not exist at year 52 in the merged history) is **orphaned**: skipped deterministically and listed by `stw world check`. Never a panic, never a guess.

### 5. Simulation versioning

- A simulation is identified by `"<layer>/<name>@<N>"`. **N covers code, every parameter table (species tables included), the hash function, numeric helpers (S5's own sin/cos) and the state encoding.** S5 found that every calibration change changed every hash, so a version that pinned code but not tables would let saved worlds drift. This adopts S5's amendment 2 and extends it to helpers and encoding.
- Old versions are frozen modules (`growth::v1`, `growth::v2`), never edited. Each version ships a golden fixture (an event log plus expected state hashes at several world times) in the owning layer's tests; CI fails if any old version's output changes (`world-state.sim_golden_drift` = 0).
- Toolchain bumps (`rust-toolchain.toml`) run every golden fixture; IEEE basic operations are stable across rustc versions, but the fixtures prove it rather than assume it.
- **Retirement** (ADR 0007 Consequences says "or its outputs pinned in the cache before retirement"; a cache is evictable, so that is not storage): a version may be removed only after every event using it in the worlds the project hosts has been superseded by a `snapshot` event pointing at a content-addressed state blob. Retirement needs a human-approved task.

### 6. State identity and caching

- `state_id(target, T) = BLAKE3("stw.state/1" || key words || ids of the replayed events in replay order || T rounded down to the last step any started process took || live dependencies)`, where live dependencies are the `generator_version` of every layer in `reads`, `world_seed` and the data build id. Event ids already cover `sim` and `params`, so a version change gives a new id.
- `state_hash` = BLAKE3 over the simulation's canonical integer state encoding. `state_id` addresses inputs; `state_hash` checks outputs. Determinism test: replay, compare `state_hash` with `expect.state`.
- **Prefix checkpoints.** Each replayed prefix (after each event, and every 10 simulated years inside long processes) is cached under its own `state_id`. Appending an event replays only the new segment. Inserting an event earlier in world time (a break at year 52 recorded after the tree was grown to 80) replays from the nearest checkpoint at or before year 52: 28 to 38 of 80 years, roughly 70% of the cost because later years are the expensive ones (S5: cost per year rises to 13 ms at age 80).
- Disk cache: `$STW_DATA/cache/world-state/<2 hex>/<state_id>.zst`, header `{state_id, state_hash, sim, encoding version}`. LRU, except **pinned** states (section 9).

### 7. Escape hatch: `snapshot`

`kind: "snapshot"` replaces a target's history up to t by a content-addressed state blob (`blobs/b3-<hash>`, stored beside the log, never in git beyond the bench size limit). Uses: retiring a simulation version, compacting very long histories, importing states from tools that cannot replay. A snapshot is honest about being output, and costs the blob size (0.6 to 2.5 MB per tree).

### 8. Object identity across base changes (conflict with `procgen-core` seeds)

`ObjectKey { cell, layer, index }` names the candidate `index` in a placement cell. But `seed4` mixes in `generator_version[layer]` ([procgen-core Seeds](../procgen-core/README.md#seeds-normative)), so **any** version bump of `trees-conifer` re-jitters every candidate and re-rolls survival. A `grow` event targeting candidate 37 would then point at a tree in a different spot, or at no tree. Rules:

1. Event targets are **self-anchored**: hermetic inputs store the anchor `(face, I, J)` in finest units. The grown object exists where its event says, whatever the base does.
2. A grown or spawned object **suppresses** base candidates of the layers it lists within a footprint radius (`params.clear_mm`), so a base tree cannot grow through a grown one.
3. Spawned objects use `index >= 2^31` in their placement cell, a range placement candidates never use (candidate counts are 2^k with small k). This needs one line in `procgen-core`'s contract.
4. Recommended to `procgen-core` (task `procgen-core-0008` is implementing placement now): derive placement offsets and survival from a separate `placement_version`, bumped rarely, so ordinary appearance changes keep `ObjectKey`s stable. Without it, rule 1 still keeps saved worlds correct, but bookmarks to unedited objects break on every bump.

### 9. Promotion (amended)

ADR 0007 point 5 lists "visited closely" as a promotion trigger. If visiting an unedited tree triggered a growth simulation, the tree you see would depend on your flight history, and the shape would change in front of you at the promotion distance, breaking AGENTS.md rule 4 (scale consistency). **Promotion therefore never changes what exists or how it looks; it only decides when a replay is computed and how long it is kept.**

| Tier | Which targets | When replayed | Eviction |
|---|---|---|---|
| P0 pinned | Targets in any bench world; bookmarked targets in the active world | At world load or log import, before the first frame that needs them | Never while referenced |
| P1 edited | Every other target with events in the active manifest | Background, nearest to the camera first | Disk LRU |
| P2 approaching | P1 targets inside the prefetch radius of the predicted camera (`flight-camera-0005`), and the destination of a fly-to (`flight-camera-0010`) from the moment the path is planned | Front of the queue | GPU pool LRU |
| none | Unedited objects | Never; base generators only | |

Making every tree a grown tree near the camera is possible, but it is a decision of `trees-conifer` (its base generator becomes a pure growth simulation of the key, with a consistency test against its far representation), not of this layer.

### 10. Coupled objects: stands and neighbours (S5 amendment 1, evaluated)

S5 proposes keying growth events by the stand whenever neighbours compete for light, because a tree's shape depends on them. Agreed that a per-tree event that reads its neighbours *live* is not self-contained. Disagreed that the stand must always be the key:

- If only one tree is edited, a stand event forces its 24 neighbours into persistent state (25 x 0.59 MB = 15 MB instead of 0.59 MB) and multiplies cold replay by 6 to 15 (2.2 to 5.2 s instead of 0.39 s), which is what decides whether replay keeps up at flight speed (Budgets).
- **Rule:** `grow` (single target) is hermetic: non-promoted neighbours enter as a captured parametric list `[dE_mm, dN_mm, height_mm, crown_r_mm, species, age_yr]` (about 16 B each in binary, 25 neighbours = 400 B) that the simulation grows back in time with a species curve and treats as light obstacles. The recipe generator is then **not** part of the replay contract (S5's alternative required versioning the recipe with the simulation). Cost: the captured neighbours do not respond to the grown tree's shade, which is a modelling simplification, recorded per event.
- **Meaning of the captured fields** (trees-conifer-0010, agreed with `trees-conifer`): `dE_mm`, `dN_mm` stem base offset from the target's anchor; `height_mm` leader top above the stem base; `crown_r_mm` the **crown-outline radius**, sqrt(A / pi) where A is the area of the crown's vertical projection outline (16 equal azimuth sectors around the stem, each to its farthest foliated shoot end: sqrt(mean r_k^2)). This is ecology's `PlantInstance.crown_r_mm` (crown area = pi r^2), so a capture copies the base-world instance's values and never grows the neighbour. On growth@3 trees it is 0.83x the farthest-node radius in stands and 0.90x open grown. How the simulation turns these numbers into shade is the simulation's own versioned business: growth@1 to growth@3 were calibrated with the farthest-node radius (multiply the outline radius by about 1.2 when authoring for them); a growth@4 would read the outline radius directly. world-state code needs no change: it stores and hashes the list but never interprets it.
- `grow-stand` (target `objects: [...]` or a `region`) is used when the neighbours are themselves meant to be grown and to compete with each other. Replay granularity is the stand; each member's state is a slice of the stand state, addressable by its own `ObjectKey`.
- Region events whose write sets overlap (two erosions, or an erosion and a stand on the same slope) form one **replay group**, replayed together in (`t`, `id`) order. Non-overlapping groups replay independently and in parallel.

## How events reach generators (contract with ADR 0002 and ADR 0006)

ADR 0002 point 3, as amended with ADR 0006, reads `generate(key, seed, inputs, events, parent_payload: Option)` and says the generator "computes the base output and then applies the events with versioned deterministic simulations". Three problems:

1. **Re-running simulations inside every `generate` call** is wrong: a node is regenerated at every LOD level and after every eviction, and an 80-year tree is 0.39 s of CPU. Simulations run once, in this layer's replay workers, and are memoized by `state_id`.
2. **"Events for this key"** is too narrow. A terrain node under an erosion region must see the event attached to its ancestor cell; a coarse node must see the summaries of grown objects below it (ADR 0007 point 6).
3. **GPU generators cannot take an event list.** They need a flag and a handle.

So `events` is delivered as an `EventView`:

```text
struct EventView<'a> {
    own:       &'a [EventRef],        // events whose target is exactly this key (object, part or cell)
    inherited: &'a [EventRef],        // region events on ancestor cells that cover this key
    state:     Option<StateRef>,      // materialized replay of own + inherited at the view's SimTime, if ready
    summaries: &'a [Summary],         // descendant summaries folded to this key (coarse nodes)
}
// GPU form, one u32 in the node record plus a slot:
//   bit 0 has_state, bit 1 has_region_delta, bit 2 has_descendant_summary, bit 3 state_pending
//   state_slot: u32 index into the owning layer's state pool
```

Rules:
- **Empty view = pure base world, bit-identical.** A build with an empty manifest must produce the same node hashes as a build without this layer (`world-state.empty_log_identity`). For 99.99...% of nodes the generator pays one branch on a flag word.
- Generators read `state`; they never call a simulation. Cheap edits that need no simulation (for example `remove`) are applied by the generator directly from `own`.
- If `state_pending` is set (replay not finished), the generator renders from `summaries` or `expect.summary` (the grown tree's height and crown as an impostor) and falls back to the recipe only for detail. The bench counts these frames (`world-state.replay_misses`).
- Proposed replacement wording for ADR 0002 point 3's second sentence: "`events` is the world-state view for this key (ADR 0007): its own events, region events inherited from ancestor cells, the memoized replay state, and folded summaries of descendants; the generator reads the replayed state and never runs a simulation itself, so with an empty view the output is the pure base world."

### Address index

- All event targets sorted by a per-face Morton code of their anchor in finest units. A cell's footprint is one contiguous Morton range, so "does this node's subtree contain events?" is a range query. As built (`world-state-0003`): one sorted u64 array per face plus a radix table over the top log2(n) Morton bits, so the first code >= the range start is one table read and a short scan; empty buckets and whole-bucket ranges answer from the table alone. (A single u128 array with binary search measured p99 3.2 us, see `experiments.jsonl`.)
- Region events are few; their cells sit in a hash set. **Correction:** the original text said a node checks its ancestors "only when the subtree query hits". That is wrong: a node inside a region has no point events of its own, so the subtree query misses and the inherited region would be lost. As built, a 33-bit mask of levels that hold region events limits the ancestor walk to those levels, for every node.
- Queried once per **newly allocated** node on the CPU (S1b: CPU slot allocation handles about 750 allocations per frame at 2 px), never per frame per node. The resulting flags go into the node record, so GPU selection and generation see them for free.

### Consistency (ADR 0007 point 6)

Every simulation's `summary(state)` returns a fixed `Summary { height_mm, crown_radius_mm, crown_base_mm, leaf_area_cm2, bbox_mm[6], layer_slots[8] }` for objects, and for regions a per-cell `{mean_height_delta_um, cover_delta_q16, albedo_delta_q16}`. This layer folds them up the cell hierarchy by area weight and hands them to coarse generators in `EventView.summaries`. The owning layer's consistency test then covers grown objects too: a grown tree's impostor at 3 km must match the downsampled render of its mesh (same test as recipe trees, `trees-conifer` metric).

## Bookmarks (amended)

ADR 0007 point 7 puts bookmarks in the same log. If they were, adding a bookmark would change the log of its target and so its `state_id`, invalidating caches for no reason, and personal bookmarks would travel with shared world edits. **Same file machinery, separate stream** (`bookmarks.jsonl`, schema `stw.bookmark/1`), excluded from every state id:

```json
{"schema":"stw.bookmark/1","name":"twin-peaks-fir","target":{"object":{"cell":[4,20,30930,271673],"layer":"trees-conifer","index":37}},
 "world":"b3:<manifest id>","t":"662774400000000",
 "pose":{"frame":"target-enu","offset_mm":["-12000","-9000","4000"],"yaw":2863311531,"pitch":4199523578,"roll":0},
 "author":"roman"}
```

- The pose is relative to the target's anchor in its local east-north-up frame (`planet-shape`), not absolute ECEF, so it survives terrain and data changes and re-seating. Angles are binary angle units (`yaw` 2863311531 = 240 degrees, `pitch` 4199523578 = -8 degrees).
- `world` (optional) names the manifest the bookmark was made in: a bookmark to "my grown fir" means something only in a world containing that grow event. `t` (optional) fixes the view time (here 2021-01-01T12:00 TT), for example to show the tree at age 40.
- `flight-camera` resolves a bookmark to a `CameraState`; `flight-camera-0010` flies between two of them.

## Multi-contributor logs and merging (the community angle)

ADR 0007 calls the log "mergeable", which is the point of the community: "here is my grown grove at these addresses". What that means precisely:

- A **log** (`stw.log/1`) is one contributor's file: a header line `{schema, log_id, author, base: "NP-1991-2020@<build>"}` followed by events. Append-only.
- A **world manifest** (`stw.world/1`, TOML) names the base build and an **ordered list of logs, lowest precedence first** (overlays, as in a layered filesystem), each pinned by the hash of its content. `world_id` = hash of the canonical manifest. Same manifest, same world, on every machine.
- **Per-target history** is the union of events on that target from all listed logs, linked by `after` into a DAG. Merge rules, applied in order:
  1. **Duplicates** (same `id`) collapse. Two people importing the same grove agree automatically.
  2. **Linear** history: replay as is.
  3. **Concurrent branches** (two events whose `after` sets do not include each other): each simulation declares, per pair of kinds, whether they **commute** (two `break-limb` on different limbs: both apply, ordered as in Event model section 4) or **conflict** (two `grow` on the same tree, two breaks of the same limb, any genesis event against another). Conflicts resolve to the branch from the **higher-precedence log**; the other branch is not applied and is listed by `stw world check` with both authors, so the loser can rebase onto the winner (re-author with `after` pointing at the winning event). Nothing is dropped silently.
  4. **Orphans** (events whose precondition fails in the merged history) are skipped and listed (section 4).
- Example: Ana grows fir 37 (event A, `after: []`); Ben, from his own copy, grows the same fir with a different species salt (event B, `after: []`) and then breaks limb 17 (C, `after: [B]`). A manifest listing Ana's log above Ben's replays A only; B conflicts with A and loses, and C becomes an orphan if limb 17 does not exist in A's tree at year 52, or applies if the simulation declares `break-limb` valid on any tree with that node (a declaration each simulation makes and tests). Swapping the two logs' order in the manifest swaps the winner. Both outcomes are deterministic and both are reported.
- Why not a CRDT that merges everything automatically (Shapiro et al. 2011, "Conflict-free Replicated Data Types")? Physical events do not commute in general: growing a tree twice is not one tree. Forcing an automatic order would hide real disagreements; overlays plus reported conflicts make the choice explicit and still deterministic.
- Logs are data; simulations are code in this repository. Importing a log runs only registered simulations, with parameters validated against bounds, and each simulation's `cost_estimate(params)` lets the manifest validator reject events above a per-event cost cap (default 60 CPU seconds). Signing logs (ed25519 over event ids) is deferred until the community opens.

### As built (`world-state-0006`)

Code: `src/merge.rs` (rules), `src/world.rs` (`Manifest`, `World::open_with`), `src/check.rs` and `src/bin/stw-world.rs` (`stw world check`). Tests: `tests/merge.rs`. Decisions made while building, each a refinement of the rules above:

- **Log pin = content hash, not file hash.** `Log::content_hash` = BLAKE3 of the canonical log: canonical header line, then the distinct canonical event lines sorted by (id, bytes). Line order, JSON layout and repeated identical lines do not change it; any change to a record (an `expect` included) does. A log written in that form has file hash = content hash, so Two Trees' existing pin stayed valid.
- **`world_id` = BLAKE3 of canonical JSON `{schema, base, present, cost_cap_cpu_ms, logs: [content hashes in precedence order]}`.** File names are not in it (renaming a log is the same world; they were before). This changed Two Trees' world id from `b3:0f6d1c01...` to `b3:d190830d...`; its two bookmarks were updated. New optional manifest key `cost_cap_cpu_ms` (default 60000).
- **Duplicates:** same id, different `expect`/`sig` (possible, they are outside the id): the copy from the highest-precedence log is kept, then the bytewise smallest line; the id is listed in the report.
- **Event precedence** = highest log holding it. **Conflict winner:** higher precedence, then earlier `t`, then smaller id (needed because two concurrent events can sit in one log, and line order must not matter).
- **Dominance, not greedy.** An event loses if *any* eligible concurrent conflicting event outranks it, even one that itself lost elsewhere. Greedy acceptance in rank order would apply more events, but then swapping two logs changes the fate of events in a third log and one new high-precedence event can flip statuses far away. With dominance, swapping two adjacent logs flips exactly the winners of pairs whose precedence order reverses (property-tested). Cost: conservative; the loser's author rebases.
- **Losing does not cascade.** As in the Ana and Ben example, C (after the losing B) is judged on its own: it applies to A's tree if the simulation declares `break-limb` commutes with `grow` (`toy-walk@1` now does), and replay then checks its precondition. Only **missing history cascades**: an event with any ancestor id not present in the world is a merge orphan, because its concurrency with other events is unknowable.
- **Commute** requires both events to name the same registered simulation and `commutes(a, b) && commutes(b, a)`. **Unregistered simulations** (the `stw-world` binary links only `toy-walk@1`) merge conservatively (commute with nothing), are not validated or replayed, and are listed as "unverified", not rejected. `World::open` and `World::from_events` use an empty registry; `open_with` / `from_events_with` take one.
- **Statuses:** every distinct event is applied, conflicted, orphaned (merge: missing ancestor; replay: precondition failed) or **rejected** (`Sim::validate` failed or cost estimate over the cap). A fourth category beyond the task's "applied + conflicted + orphaned", because a rejected event fits none of those. The report checks `distinct = applied + conflicted + orphaned + rejected` and `lines = distinct + duplicates`.
- **Env drift, as built:** a log whose header `base` differs from the manifest's. The geometric test (a base tree now inside a grown crown) needs the owning layer's placement and is not wired.
- **`stw world check <manifest> [--json PATH] [--threads N] [--no-replay]`** (binary `stw-world` until a workspace `stw` front end exists; a front end calls `check::cli(args, &registry)` with every simulation linked). At most 18 summary lines; details in canonical JSON (`stw.world-check/1`, default `$STW_DATA/reports/world-check/<name>-<id>.json`). Exit 0 clean, 1 issues, 2 cannot open. The report has no times or thread counts in it: byte-identical on 1 and 16 threads in separate processes (test).
- Merge cost is O(k^2) pairs per replay group of k eligible events; fine for hand-made histories, revisit before a group holds thousands.

**Where logs live:** bench worlds in git under `bench/worlds/<name>/` (manifest, logs, blobs; at most 64 KB per world, enforced by a test); personal worlds under `$STW_DATA/worlds/<name>/`; a community world registry later (Open questions).

## Three worked examples

The keys are illustrative. They use Twin Peaks' face-4 coordinates from `planet-shape-0003`, (u, v) = (-0.9225, -0.3986), so s = 0.0294976, t = 0.2590884 under the quadratic projection. The summit (3,453 m) is above the Wasatch subalpine fir band (about 9,000 to 10,500 ft, S5), so the real Two Trees fir will be a candidate chosen from `ecology` placement lower on the flank. The placement level 20 is a placeholder until `trees-conifer` fixes its own. Hashes are shortened placeholders.

### Example 1: grow a tree

```json
{"schema":"stw.event/1","id":"b3:4c1e...",
 "target":{"object":{"cell":[4,20,30930,271673],"layer":"trees-conifer","index":37}},
 "t":"-1893499200000000","kind":"grow","sim":"trees-conifer/growth@1",
 "params":{"species":"abies-lasiocarpa","years":80,"salt":0,"clear_mm":4000},
 "inputs":{"mode":"hermetic","anchor":[4,"126691024","1112776201"],
           "ground":{"elev_mm":3100000,"slope_brad":95443718,"aspect_brad":1073741824},
           "climate":"NP-1991-2020/prism-800m@1:cell-77412",
           "neighbors":[[2500,-1200,9800,1900,"abies-lasiocarpa",70],[-3100,800,12400,2300,"picea-engelmannii",95]]},
 "after":[],"author":"roman",
 "expect":{"state":"b3:91f0...","summary":{"height_mm":14200,"crown_radius_mm":3300,"crown_base_mm":0}}}
```

- `t` = 1940-01-01T00:00 TT (germination). With the world viewed at the baseline present, the tree is 80 years old; `time-slider` can show it at any age.
- `slope_brad` 95443718 = 8.0 degrees; `aspect_brad` 1073741824 = 90 degrees (east). The anchor (I, J) lies inside cell (4, 20, 30930, 271673): I >> 12 = 30930, J >> 12 = 271673.
- 693 B canonical as printed (measured on this example with the shortened hashes); about 810 B with full 64-hex `id` and `expect.state`. S5's minimal grow event was 140 B (no captured neighbours or climate). Replay: 0.39 s on one core (S5).

### Example 2: break a limb

```json
{"schema":"stw.event/1","id":"b3:a83d...",
 "target":{"part":{"object":{"cell":[4,20,30930,271673],"layer":"trees-conifer","index":37},
                   "path":"17","surf_level":0,"u":0,"v":0}},
 "t":"-252504000000000","kind":"break-limb","sim":"trees-conifer/breakage@1",
 "params":{"cause":"snow-load","keep_q16":0,"snag_years":15},
 "inputs":{"mode":"hermetic"},
 "after":["b3:4c1e..."],"author":"roman"}
```

- `t` = 1992-01-01T00:00 TT, year 52 of the growth process. Replay advances growth to year 52, removes node 17's subtree (`keep_q16` 0 = snapped at its base), leaves a dead snag for 15 years (S5 noted that dead limbs persisting is missing from the spike), then continues growth to year 80 with the changed light and vigour.
- `path` "17" is the stable node id the growth simulation assigns in its deterministic creation order. Stable because the event pins `trees-conifer/growth@1` through `after`; under another version, node 17 would be a different limb, which is exactly why versions are pinned. A user picks the limb by a ray hit that returns this `PartKey`.

### Example 3: erode a region

```json
{"schema":"stw.event/1","id":"b3:e027...",
 "target":{"region":{"cells":[[4,13,241,2122]]}},
 "t":"-3155716800000000","kind":"erode","sim":"terrain/erosion@1",
 "params":{"years":100,"res_level":24,"precip_mm_yr":1000,"salt":0},
 "inputs":{"mode":"live","reads":["terrain","soil","geology"],"halo_cells":1},
 "after":[],"author":"roman"}
```

- `t` = 1900-01-01T00:00 TT, 100 years to the baseline. Level 13 is about 1.1 km mean (9,220 km / 2^13); at Twin Peaks slightly smaller. `precip_mm_yr` 1000 is an UNVERIFIED round figure for the high Wasatch (PRISM will supply the real value).
- `live`: replay reads the current terrain, soil and geology inside the cell plus a one-cell halo; their `generator_version`s enter the state id. Output: a height delta field at level 24 (0.5 m), 2048 x 2048 = 4.2 M samples, 8.4 MB as i16 mm before compression (mostly near zero, per the erosion rates above). Sediment leaving the cell is dropped at the boundary (write set = the cell; read set = cell plus halo).
- Cost, **estimate, not measured**: an integer (fixed-point) hydraulic scheme at about 100 ns per cell-step on one core and 10^3 steps is 420 s single-threaded or about 50 s on 8 threads; integer arithmetic on the GPU is bit-exact (`procgen-core` measured CPU/GPU identity for integer paths) and integer atomics are order-independent, so a GPU port is allowed and would be about 0.4 s at 10^10 cell-steps per second. Region events are therefore P0/P1 work done at import, never on approach.

## Determinism rules for replayable simulations (normative)

Stronger than ADR 0007 point 4, because of the float-feedback problem:

1. The **entire simulation state** is bit-exact on every machine, not only discrete decisions.
2. Allowed arithmetic: integers and fixed point anywhere, CPU or GPU (integer atomics only for shared accumulators); IEEE 754 f64 on the CPU using only + - * / sqrt, with transcendental functions from the simulation's own versioned code (S5's Taylor sin/cos of a binary angle) or the pure-Rust `libm` crate pinned in the workspace (as `flight-camera` does). Rust does not contract a * b + c into FMA, and that must stay true (no `mul_add`, no fast-math crates).
3. Forbidden: float reductions across threads, platform libm, float GPU arithmetic in any value that feeds back into the state, iteration over hash maps with random state, wall clock, thread count as an input.
4. Randomness only from `procgen-core` seeds or an integer hash of (target key words, world time, local id), versioned with the simulation.
5. The canonical state encoding is integer-only, so `state_hash` is cross-machine comparable.
6. Rendering derived from state (meshes, needles) may use float GPU math freely, because it does not feed back.

## Inputs

- `procgen-core`: `CellKey`, `ObjectKey`, `PartKey`, `words()`, `seed4`, `WorldSeeds` (`world_seed`, `generator_version`), `to_s2_cell_id` not needed.
- `core-coords`: `SimTime` (`core-coords-0006`, not yet implemented; until then an i64 newtype with the same meaning).
- `planet-shape`: key and finest-unit anchor to ECEF and local ENU frame (bookmark poses, fly-to).
- Owning layers: implementations of the `Sim` trait, registered at startup.
- `flight-camera`: predicted camera poses and fly-to destinations for P2 prefetch (`flight-camera-0005`, `0010`).
- Files: world manifest, logs, blobs, bookmarks (formats above).

## Outputs (contract)

A Rust crate `stw-world-state` (CPU only; GPU-facing data goes through `streaming` and the owning layers' pools):

```text
// schema
struct Event { id: EventId, target: Target, t: SimTime, kind: Kind, sim: SimId, params: Params,
               inputs: Inputs, after: Vec<EventId>, author: String, expect: Option<Expect> }
enum Target { Cell(CellKey), Region(Vec<CellKey>), Object(ObjectKey), Objects(Vec<ObjectKey>), Part(PartKey) }
fn Event::canonical_json(&self) -> String           // RFC 8785
fn Event::compute_id(&self) -> EventId              // BLAKE3-256, "b3:" hex

// worlds
fn World::open_with(manifest: &Path, reg: &SimRegistry) -> Result<World>  // loads logs, verifies pins, merges, validates
fn World::open(manifest: &Path) -> Result<World>    // same, no registered simulations (conservative merge)
fn World::id(&self) -> WorldId
fn World::check(&self, reg, replay: bool, threads) -> Report   // conflicts, orphans, rejected (cost cap), env drift
fn check::cli(args, reg) -> exit code               // `stw world check`
fn World::history(&self, target) -> &[EventRef]     // merged, replay order

// generators
fn World::view(&self, key: AnyKey, t: SimTime) -> EventView     // own, inherited, state, summaries
fn World::subtree_has_events(&self, key: CellKey) -> NodeFlags  // for streaming, per new node

// simulations (implemented by owning layers)
trait Sim {
    fn id(&self) -> SimId;                            // "trees-conifer/growth@1"
    fn kinds(&self) -> &[Kind];
    fn commutes(&self, a: &Event, b: &Event) -> bool;
    fn validate(&self, ev: &Event) -> Result<CostEstimate>;
    fn init(&self, target: &Target, inputs: &ResolvedInputs) -> State;
    fn advance(&self, s: &mut State, to: SimTime);
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan>;
    fn encode(&self, s: &State) -> Vec<u8>;          // canonical, integer-only; state_hash = BLAKE3 of this
    fn summary(&self, s: &State) -> Summary;
}
fn register(sim: Box<dyn Sim>)

// replay and cache
fn World::request(&self, target, t, priority: Tier)   // enqueue
fn World::poll(&self) -> Vec<Ready { target, state_id, state: StateRef }>
fn replay_clean(world, targets, threads) -> Vec<(Target, StateHash)>   // bench, empty cache

// bookmarks
fn Bookmarks::load(path) -> Bookmarks
fn Bookmark::resolve(&self, world: &World) -> (AnchorEcef, LocalPose)
```

Guarantees:
1. Same manifest and files give the same `world_id`, merged histories, `state_id`s and `state_hash`es on every machine and thread count.
2. An empty manifest leaves every generator's output bit-identical to the base world.
3. No event is ever silently dropped: conflicts, orphans and drift are reported by `check`.
4. A simulation version's output never changes once released (golden fixtures).
5. The main-thread cost per frame stays within the budget below regardless of how many events the world holds (index queries only for new nodes).

## Budgets

**Frame (GPU):** 0 ms of its own. Flags cost one branch in generators. Uploads of materialized states are charged to `streaming`'s upload budget: the compact form is 1.25 MB per tree, about 0.1 ms of PCIe 4.0 x16 transfer, amortized across frames.

**Frame (CPU main thread):** <= 0.1 ms p99: index queries for newly allocated nodes (S1b: about 750 per frame at 2 px; about 20 comparisons each) plus draining the ready queue.

**Replay workers (CPU, off the frame):** 2 of 16 logical cores while flying (the render thread, streaming and the OS keep the rest); all idle cores when stationary or loading.

**VRAM:** 64 MB for materialized states near the camera, about 50 trees in the 1.25 MB compact form. GPU encoding owned by the layer that renders the state.

**RAM:** index 32 B per event (10^6 events = 32 MB); hot states up to 512 MB.

**Disk:** logs about 150 B (minimal) to 1 KB (hermetic grow with captured neighbours) per event (S5 and examples above); cache 2 GB default LRU under `$STW_DATA/cache/world-state/` (about 3,400 trees at 0.59 MB), pinned states exempt.

**Measured (`world-state-0005`):** the replayable state of growth@1 is larger than the 1.25 MB compact form assumed above, because replay needs the buds too (f64 directions) and keeps 24 B nodes: the 80-year Twin Peaks fir (97,810 segments) is **3.06 MB raw, 1.96 MB in the cache file** (zstd level 3). Loading it from a warm page cache (read, zstd decode, BLAKE3 check) took **p50 10.3 ms, p99 47.3 ms**, plus 5.3 ms p50 to decode into the simulation's structures (200 loads, load average 45 on 16 threads, so the tail is contention). Write 189 ms. The compact render form (S5 `encode_compact`, 0.59 MB) remains the upload format; the replay state and the render form are different things, and the budget numbers above about VRAM refer to the render form.

### Replay cost budget at flight speed

The question ADR 0007's "how we would know we were wrong" asks: can replay keep up with the camera?

- **Approach.** A grown tree must be fully materialized by `d_full` = 1.5 km (8.7 px tall at 1080p). Flight is capped at v/d <= R = 4.47 /s (`flight-camera`), so going from distance d_pre to d_full takes at least ln(d_pre / d_full) / R. A cold replay of cost c needs d_pre = d_full x e^(R c).
  - Lone tree, c = 0.39 s: **d_pre = 8.6 km**. Fine: P2 prefetch inside about 9 km of the predicted camera.
  - Stand of 25, c = 2.2 s (16 threads): d_pre = 1.5 km x e^9.8 = 28,000 km at the cap. Impossible on approach at the cap, so **stands are P0 or P1 work** (materialized at load), or come from the disk cache. At the Dive's own rate (v/d of 0.5 to 0.8 /s, `flight-camera`), d_pre = 8.7 km, which works.
  - From the disk cache, c = about 2 ms (0.59 MB read plus decompressing 1.25 MB; estimate). **Measured in `world-state-0005`: about 16 ms p50** (10.3 ms load of a 1.96 MB file plus 5.3 ms decode, loaded machine): d_pre = 1.5 km x e^0.07 = 1.61 km, still effectively no prefetch. The lateral-flight cached limit below drops from about 750 to about 90 per km^2 per 2 workers at that cost; shrinking the replay state (f32 bud directions are not allowed, but quantized integer directions are) is the lever if that matters.
- **Lateral flight** at 447 m/s, 100 m above ground (`stress-1000mph-100m`): new targets enter a disk of radius d_pre at 2 x d_pre x 0.447 km/s.
  - Cold, d_pre = 8.6 km: 7.7 km^2/s. With 2 workers and c = 0.39 s, sustainable **promoted density <= 0.67 per km^2**.
  - Cached, d_pre = 1.5 km: 1.34 km^2/s, with c = 2 ms, **<= 750 per km^2**.
- **What this means.** Hero objects (Two Trees, bookmarked groves, edits people make by hand) stream at flight speed: cold if sparse, from cache if dense. **A fully grown forest of individually persistent trees does not, yet:** 5 x 10^4 to 2 x 10^5 stems per km^2 is 70 to 270 times the cached limit, and 3,000 near-field trees at 1.25 MB each would not fit VRAM. The path: a `grow-stand` over a region publishes stand-structure statistics (height distribution, crown sizes, gaps) that the recipe generator consumes as a conditioned input, with only near-field or edited trees materialized individually. That is a contract between this layer and `trees-conifer`, to be designed when `trees-conifer` is specced (task `world-state-0007`).
- **Long histories** cost only their new segments thanks to prefix checkpoints (Event model section 6). A history of N appended events on one tree is replayed once, not N times.

## Bench replay-determinism test (`world-state.replay_determinism`)

Defined here, run by `bench` (it joins the hygiene stage of the gate, before perf):

1. Input: every bench world, starting with `bench/worlds/two-trees/` (manifest, one log with two hermetic `grow` events, bookmarks, `expect` hashes).
2. Fresh empty cache directory. `replay_clean` rebuilds every target at the manifest's present time, **twice in separate processes**: once with 1 worker, once with all logical cores. Release build; nightly also debug and `target-cpu=native`.
3. Pass when all `state_hash`es are identical across both runs **and** equal to `expect.state`. Any mismatch fails the gate and prints target, event id and the first differing node (the simulation's `encode` order makes that cheap).
4. Negative controls in the same run: one parameter changed by 1 (hash must differ); a `sim` version string changed (must be reported as a version mismatch, not a hash mismatch); a log with an orphan and a conflict (must be reported, replay must still succeed).
5. Also run: every simulation version's golden fixture (`world-state.sim_golden_drift` = 0) and an empty-manifest run of the same path (`world-state.empty_log_identity`).
6. Quick mode: Two Trees is 2 x 0.39 s of replay (S5), well inside 60 s. Cross-machine: the gate runner and nightly compare hashes against `expect` written on the reference machine; aarch64 and a second x86 machine join when available.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `world-state.replay_determinism_pass` (data-accuracy test) | `bench/worlds/two-trees`, clean cache, 1 and N threads, 2 processes | 100% identical and equal to `expect` | **100%** (2/2 targets, 1 and 12 threads (all the process may use), two processes, debug-with-opt and release builds agree; one machine). Test `layers/trees-conifer/tests/two_trees.rs` |
| `world-state.sim_golden_drift` (hygiene) | per-version fixtures in owning layers | 0 changed hashes | **0** for `trees-conifer/growth@1` (`tests/growth_v1.rs`: the port reproduces S5's own hashes for the 3x3 stand at 45 years and the lone tree at 80) |
| `world-state.empty_log_identity` (hygiene) | `dive-orbit-to-valley` frames 0, 1000, 3000, empty manifest vs layer disabled | identical node hashes | not measured |
| `world-state.merge_order_independence` (correctness) | property test: 10^4 random logs with duplicates, forks, orphans; permuted file order, same manifest | identical `world_id`, histories, reports | **10^4 of 10^4** worlds identical under shuffled lines and renamed files (73,192 distinct events; 10,168 conflict pairs, 4,624 merge and 23,993 replay orphans, 2,332 rejected, 14,005 duplicates); adjacent precedence swaps flip exactly the 2,447 order-reversed conflict winners, nothing else; 0 unaccounted events. 200 more worlds through files on disk. `tests/merge.rs` |
| `world-state.replay_misses` (perf, gate) | `flyto-two-trees` (flight-camera-0010) and `stress-1000mph-100m` with a synthetic promoted set at 0.5 per km^2 cold and 500 per km^2 cached | 0 frames with a promoted target inside `d_full` lacking state | not measured |
| `world-state.cold_replay_s` (perf reference) | 80-year lone `abies-lasiocarpa`, 1 core | <= 1.0 s | **1.19 s** Twin Peaks fir (80 y, open grown), 1.83 s Brighton fir (65 y, 3 neighbours), release, 1-thread pool, **load average 54** (S5: 0.39 s at load 19 to 27; S5's own binary took 1.37 s for the same 80-year tree in this session, so the port is not slower). Not trustworthy until rerun idle. **Remeasured 2026-12-11 (`world-state-0006`), one tree per process: CPU (user) time 0.46 to 0.50 s Twin Peaks, 0.65 to 0.69 s Brighton (3 runs each, load 24 to 39), so the work meets 1.0 s; wall time 1.08 to 2.80 s and 1.66 to 5.31 s, which is contention (both trees together: 1.15 to 1.20 s CPU against 2.6 to 11.9 s wall at load 57 to 68).** Load never fell below 23 in about 30 minutes of trying |
| `world-state.main_thread_ms_p99` (perf) | `stress-1000mph-100m` | <= 0.1 ms | not measured |
| `world-state.index_query_ns_p99` (perf) | microbench, 10^6 events | <= 200 ns | **798 ns** (p50 206 ns), `examples/index_bench`, 1% region events, load average 30 with 71 runnable threads. Target not met; remeasure idle. **Remeasured 2026-12-11: p99 2,036 to 2,191 ns, p50 536 to 575 ns, batch mean 957 to 2,473 ns (5 runs, load 23 to 64; index code unchanged).** Could not reproduce 798 ns even at lower load average, so load average is not capturing the contention (memory-bound neighbours); the number needs an idle machine or a cycle count, not more runs |
| `world-state.event_bytes` (size) | Two Trees log, canonical JSON | <= 1 KB per hermetic `grow` | **868 B** (open grown) and **1,004 B** (3 neighbours), with `expect` and provenance notes |
| `world-state.env_drift` (consistency) | Two Trees after a `trees-conifer` version bump | reported, 0 silent changes | not measured |

## Reference material for evaluation

- Spike S5: [spikes/s5-tree-growth/README.md](../../spikes/s5-tree-growth/README.md), gallery entries 120 (tree at 10, 40, 80 years; 5x5 stand; cost vs age).
- Palubicki W. et al. 2009, "Self-organizing tree models for image synthesis", ACM TOG 28(3). Runions A., Lane B., Prusinkiewicz P. 2007, "Modeling trees with a space colonization algorithm", Eurographics Workshop on Natural Phenomena.
- Crowther T. W. et al. 2015, "Mapping tree density at a global scale", *Nature* 525: 201-205. FAO 2020, *Global Forest Resources Assessment 2020*.
- Portenga E. W., Bierman P. R. 2011, "Understanding Earth's eroding surface with 10Be", *GSA Today* 21(8): 4-10.
- Bettner P., Terrano M. 2001, "1500 Archers on a 28.8: Network Programming in Age of Empires and Beyond", GDC 2001. Fowler M. 2005, "Event Sourcing". Shapiro M. et al. 2011, "Conflict-free Replicated Data Types", SSS 2011.
- RFC 8785 (JSON Canonicalization Scheme); BLAKE3 specification (O'Connor, Aumasson, Neves, Wilcox-O'Hearn 2020).
- Evaluation of grown trees against reality (terrestrial lidar scans of subalpine fir, site-index curves) belongs to `trees-conifer`.

## Proposed amendments to ADR 0007

ADR 0007 is Proposed. Its core (inputs not outputs, replay, versioned simulations, cache) is supported by S5's numbers: 78 B per event against 0.59 to 2.47 MB per tree, 0.39 s replay, bit-exact across thread counts. These amendments fix the parts that are wrong or weaker than an alternative; a summary is appended to the ADR.

| # | ADR text | Problem | Amendment |
|---|---|---|---|
| A1 | Point 4: saved worlds never silently change | Simulations read the base world, which changes with every `generator_version` bump and data build | Hermetic inputs by default for objects, live inputs with base versions in the state id for regional processes (Event model section 3) |
| A2 | Point 3: events "applied in order" | Log order is not world order (break at year 52 of an 80-year grow) | Replay in world time; processes over intervals; `after` DAG for causality and merging (section 4) |
| A3 | Point 4: "every discrete decision from integer hashing" | Iterated simulations feed float state back into decisions; tolerance does not bound divergence | Whole state bit-exact; allowed arithmetic listed (Determinism rules) |
| A4 | Point 5: promote objects "visited closely" | Running a simulation because someone flew by changes what exists depending on flight history, and pops at the promotion distance | Promotion is scheduling only, never semantics (section 9) |
| A5 | Point 7: bookmarks in the same log | Bookmarks would invalidate state caches and mix personal with shared data | Separate stream, excluded from state ids; pose in the target's local frame |
| A6 | Point 3: cache key `hash(address, log prefix, sim versions)` | Misses live base dependencies; no output check | `state_id` over event ids plus live dependencies; `state_hash` plus `expect` for cross-machine checks |
| A7 | (none) | Coupled objects: a tree's shape depends on its neighbours (S5) | Hermetic `grow` with captured parametric neighbours, `grow-stand` when neighbours are also grown; overlapping region events replay as a group (section 10). S5 amendment 1 adopted for mutual competition only |
| A8 | Consequences: "outputs pinned in the cache before retirement" | A cache is evictable, so that is not storage | `snapshot` events with content-addressed blobs (section 7) |
| A9 | (none) | `generator_version` in `seed4` re-jitters every candidate on a bump, orphaning `ObjectKey` targets | Self-anchored targets, suppression footprint, spawn index range >= 2^31; recommend a separate `placement_version` in `procgen-core` (section 8) |
| A10 | Consequences: log is "mergeable" | No rules given | Manifests with ordered overlays, per-target DAG, declared commuting kinds, reported conflicts and orphans |
| A11 | ADR 0002 point 3 (amended): generator "applies the events" | Would rerun simulations at every LOD and eviction; "events for this key" misses ancestors and descendants | `EventView` with memoized state, inherited region events and summaries; replacement wording above |
| A12 | Point 4 (versions) | Version must pin more than code (S5 amendment 2) | Version covers code, parameter tables, hash and numeric helpers, state encoding; golden fixtures per version |
| A13 | Context: "hundreds of billions of trees" | Off by 10x | 3.04 x 10^12 (Crowther et al. 2015) |

Measurable form of "how we would know we were wrong", proposed for the ADR: `world-state.replay_misses` > 0 on golden paths with prefetch enabled; cold replay of a hero tree above 1 s on one core; any `state_hash` mismatch between two machines for a released simulation version.

## Open questions

1. **Community registry.** Where shared logs live once outside people contribute (a separate git repository of logs, or a service), and whether logs are signed from day one. Logs are small enough for git (10^4 events about 4 MB).
2. **Binary log encoding.** JSONL is fine to 10^6 events. A deterministic CBOR (RFC 8949 section 4.2) form, as S5's 78 B binary suggests, may be needed later; ids would stay defined over canonical JSON.
3. **Captured neighbours vs real competition.** A hermetic single-tree `grow` treats neighbours as static obstacles grown on a species curve. How wrong does that look next to a `grow-stand` of the same patch? **Measured (`world-state-0005`, `two-trees compare`):** centre tree of S5's 5x5 stand at 2.5 m, 80 years. Grow-stand: height 11.38 m, crown radius 2.30 m, 31,235 segments. Captured neighbours (24 cones, foliage 306 mm per voxel, crown base 10%): 11.76 m (+3.3%), 2.03 m (-11.9%), 34,215 segments (+9.5%). Open grown: 11.95 m, 3.04 m, 80,551. Cones at the lone-tree mean density (102) shade too little (+62% segments); 306 is fitted on this one tree, so a second stand (other spacing, other age) should check it before anyone relies on it. **Rechecked for growth@3** (trees-conifer-0009, `conifer-eval compare`): 918 per voxel gives segments +6.4% at 2.5 m spacing but -34.6% at 3.5 m; with the captured radius as the 95th percentile foliage radius instead of the farthest node, 918 gives +51.0% and +2.6%. No constant fits both spacings, so the uniform cone is the limit. **`crown_r_mm` defined (trees-conifer-0010, agreed with `trees-conifer`; contract text in section 10):** the crown-outline radius, sqrt(projected crown outline area / pi), the same quantity as ecology's `PlantInstance.crown_r_mm`. A shape built on it (foliage mass from crown area, open-grown radius curve back in time, crown base receding with competition, 1.2x spread) halves the error: mean |segments error| 12.2% vs 23.4% over 9 stands, per-spacing means +16.9% at 2.5 m and -10.3% at 3.5 m (cone: +11.7% and -36.1%). It is a `trees-conifer` growth@4 candidate, not in growth@1 to @3. One centre tree is chaotic at about 8 points (a 0.5% input change moved it from +20% to +12%), so this comparison needs several stands. Replay cost with 24 neighbours is close to the whole stand's (the light grid must cover them), about 8 to 11 s at load 50. **Adopted in `trees-conifer/growth@4`** (trees-conifer-0011), constants refitted on growth@4 trees (mass 300 m of shoot per m^2 of crown-outline area, crown base 1.0 - r / r_open): mean |segments error| 11.2% over the same 9 stands (+13.3% at 2.5 m, +15.0% at 3.0 m, -8.2% at 3.5 m); it reads `crown_r_mm` as the outline radius directly.
4. **Layer name to u16 table.** `ObjectKey.layer` is a u16; the workspace has no published name to id table yet. Needs one owner (`procgen-core` is the natural one). `stw-world-state` ships a PROVISIONAL table (`src/layers.rs`, LAYERS.md order from 1); growth@1's tree key leaves the layer id out so a later table does not change grown trees. **Proposed (`world-state-0006`): [ADR 0015](../../docs/decisions/0015-layer-id-table.md)**: `procgen-core` owns the table because the id feeds every seed (renumbering a layer re-rolls its content, like a `placement_version` bump); ids frozen and append-only, never LAYERS.md positions; initial ids = the provisional table, so nothing changes. Needs a human to accept, then a small procgen-core task moves `layers.rs`. Resolved: ADR 0012 and ADR 0015 (accepted) make `procgen-core` the owner of a frozen, append-only table starting from this provisional one. Moved in `procgen-core-0010`: the table is `stw_procgen_core::layers`, re-exported as `stw_world_state::layers`; `src/layers.rs` here is deleted.
5. **GPU simulations.** Integer-only GPU simulations are allowed by the rules here; float GPU growth is not. Is a fixed-point growth port worth it? Only if many stands must be materialized at load; S5 says one tree does not parallelize.
6. **`placement_version`.** Raised with `procgen-core-0008`; without it, bookmarks to unedited objects break on every `trees-conifer` version bump.
7. **Erosion cost** is an estimate (420 s single-threaded for 1.1 km at 0.5 m for 100 years). Not on the Two Trees path; measure when `terrain` owns an erosion simulation.
8. **Time-slider semantics.** Before a `grow` event's start time, does the base recipe tree stand there, or nothing? Proposed: nothing inside the suppression footprint (the grown tree germinated on bare ground), but `time-slider` should decide.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-worldstate). Event schema `stw.event/1` with three worked examples, hermetic and live inputs, replay in world time, `EventView` contract with ADR 0002/0006, overlay merging, promotion tiers, bookmarks stream, replay budget at flight speed from S5's measurements (lone tree cold-streams with 8.6 km prefetch; stands and forests must be materialized ahead), bench replay test. Thirteen proposed amendments to ADR 0007. Follow-up tasks `world-state-0002` to `0007`.
- 2026-12-10: `world-state-0002` to `0005` built (claude-agent-ws2, branch `world-state/0002-0005-chain`). Crate `stw-world-state`: own strict JSON (integers only), RFC 8785 canonical form, BLAKE3 ids, the three worked examples as golden files (653, 493, 384 B); address index (per-face Morton radix table, region level mask; 0 mismatches vs brute force on 10^6 keys; p99 798 ns vs the 200 ns target on a loaded machine); replay engine (`Sim` trait, registry, world-time order, `state_id`/`state_hash`, prefix checkpoints, content-addressed zstd disk cache, 2-worker pool with P0/P2/P1 tiers). Spec additions found while building: `Sim::process_end` (checkpoints and the `state_id` time stop at the last process's end; without it a present far in the future planned 14,600 checkpoints per target), and the ancestor-walk correction in Address index. Two Trees slice 1: S5 ported to `layers/trees-conifer` as `growth@1` (reproduces S5's hashes), captured neighbours as foliage cones, two firs on GLO-30 sites (Twin Peaks west flank 2,952 m, 80 years, open grown; above Lake Mary near Brighton 2,893 m, 65 years, 3 placeholder neighbours), `replay_determinism_pass` 100%. Not done: `EventView.state` and `summaries` are stubs; merging and conflict resolution (`world-state-0006`) refuse two genesis events on one target instead.
- 2026-12-11: `world-state-0006` built (claude-agent-ws3, branch `world-state/0006-manifest-and-merge`). `Manifest` (`stw.world/1`, new optional `cost_cap_cpu_ms`), log pins as content hashes, `world_id` without file names, dominance merge (duplicates, rejected, missing-ancestor orphans, conflicts by precedence then `t` then id, no cascade from losers), `World::check` and `stw-world check` (at most 18 lines plus a canonical JSON report, identical on 1 and 16 threads in two processes). Property test 10^4 random worlds: identical ids, histories and reports under shuffled lines and renamed files; adjacent swaps flip only order-reversed conflict winners; every event accounted. Two Trees world id changed to `b3:d190830d...` (bookmarks updated); `trees-conifer/tests/two_trees.rs` step 4 now asserts the conflict instead of a refusal (3 lines; claude-agent-trees2 is working in that layer, flagged in the journal). `toy-walk@1` now declares break and grow commute. Layer id table: ADR 0015 proposed. Remeasured cold replay (CPU 0.46 s, meets 1.0 s; wall contended) and index p99 (2.0 to 2.2 us, not reproducible against 798 ns; contention).
- 2026-12-11: `trees-conifer-0010` (claude-agent-trees4): captured-neighbour `crown_r_mm` defined as the crown-outline radius (section 10, same as ecology's instance field); open question 3 updated with a growth@4 candidate shape measured on 9 stands. Documentation only: no world-state code changed.
- 2026-12-25: Audit (audit-worldstate). Six faults, each with a test in `tests/history.rs` that failed before: two ages could share one `state_id` when an event lies before the grow; cause and effect at one instant could replay in id order; `view().inherited` came in id order; an event of another version of a simulation was applied; an event too far from the date overflowed; the JSON reader took a sign inside a unicode escape. Still open: overlapping targets (`cell` c against `region` [c], `grow-stand` against `grow`) are separate replay groups, so their conflicts are not found.
