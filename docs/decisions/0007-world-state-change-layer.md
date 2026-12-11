# ADR 0007: Persistent world state is an event log replayed by deterministic generators

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** `world-state` (new), `procgen-core`, every generator, `streaming`, `bench`
**Note:** number 0006 is reserved for the addressing ADR being written in procgen-core task 0002.

## Context

Generators (ADR 0002) make the world a pure function of (address, seed, data, time). That gives "the same tree every visit" for free, but the world can never *change and remember*: a tree that fell stays fallen, a gully erosion carved over 100 years, a tree grown by a full growth simulation, a community member's edit. Roman confirmed this is a core goal (2026-12-10): for example, two precisely grown trees at two places on Earth, with repeatable flight between them, for any pair of trees.

Storing generated geometry does not scale: a fully grown tree's branch graph is roughly 0.1 to 10 MB (estimate, to be measured), and the planet has hundreds of billions of trees.

## Decision

1. **Base world = generators.** Unchanged: pure functions of address, seed, data, time.
2. **Changes = an append-only event log keyed by address.** An event records *inputs*, not outputs: for example `{address, kind: "grow", sim: "trees-conifer/growth@3", params, years: 80}` or `{address, kind: "break-limb", year: 52, limb: 17}` or `{region, kind: "erode", sim: "terrain/erosion@1", years: 100}`.
3. **State = replay.** The state at any address is the base generator output with that address's events applied in order by versioned, deterministic simulations. Results are cached (disk and GPU) keyed by `hash(address, event log prefix, sim versions)`.
4. **Determinism is mandatory for replayable simulations**: every discrete decision from integer hashing (AGENTS.md rule 3). Each simulation is versioned; changing a simulation's behaviour is a new version, and old events keep naming the old one, so saved worlds never silently change.
5. **Promotion.** Expensive simulations (growth, erosion) run only for promoted objects or regions: those bookmarked, visited closely, edited, or used in a bench path. Everything else stays recipe-generated.
6. **Consistency still applies.** A changed object or region must keep satisfying the consistency contract with its ancestors, or must publish updated aggregate statistics to them (for example a grown forest patch updates its canopy summary for far views).
7. **Bookmarks** are named addresses with an optional camera pose, stored in the same log.

## Alternatives considered

| Option | Why not |
|---|---|
| Store generated geometry for changed things | 0.1 to 10 MB per tree; does not scale; breaks when the renderer's representation changes |
| Mutable world database (snapshot of current state) | Loses history and reproducibility; merges between contributors become conflicts on opaque blobs |
| No persistence (regenerate only) | Cannot represent the confirmed goal |

## Consequences

- Every generator interface gains an optional "apply events" step. This must be decided before the generator contract hardens (procgen-core ADR 0006, ADR 0002 amendment).
- Simulation code must be versioned and kept runnable forever (or its outputs pinned in the cache before retirement).
- The log is small, diffable, and mergeable: a natural unit for community contributions ("my grown grove at these addresses").
- Bench gains a replay test: rebuild promoted objects from the log on a clean cache and compare hashes.

## How we would know we were wrong

Replay of a long event history is too slow to stream at flight speed even with caching, or deterministic simulations prove impossible to keep bit-exact across GPU vendors and driver versions for discrete decisions.
