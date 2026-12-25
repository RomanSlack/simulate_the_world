# ADR 0310: Near plants of several layers draw into one tree frame

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-broadleaf (owner today), trees-conifer (`stand/src/shoots.rs`), shrubs (`src/near.rs`), flowers, render-core, apps/stw. Follows ADR 0026, 0045, 0095, 0106.

## Context

ADR 0026 let trees-broadleaf draw the conifers. Since ADR 0106 the conifers draw themselves, but inside trees-broadleaf's frame. `shoots.rs` takes three different things from it:

1. **The frame:** `SURFACE` with `SURFACE_FORMAT` (shade), `SUN_DEPTH` and `SUN_NEAR` (2048 square sun maps, 512 m and 56 m wide, the second since ADR 0135), `tree_shadows()`, `sun_projection()`, `near_projection()`. trees-broadleaf creates and clears all three textures; the others load them and draw on top.
2. **The tree list:** trees-broadleaf places and culls the conifers and hands them back (`with_extra`, `ExtInst`, `TreeFrameInput`).
3. **Mesh types:** `grow::{Archetype, Mesh, Vertex, Rng, LODS}`.

shrubs draws into the same frame, but repeats the three resource names as strings, so neither the compiler nor `tools/gates.py` sees that use. This meets ADR 0026's own signal for a revisit: a third client with another vertex format.

What it costs today:
- A change to the clear, the format, the units or the pass order in one layer can break the plants of two others. The list has already drifted: `ExtInst::casts` lacks the 3 m margin that broadleaf trees got later (task trees-broadleaf-0013).
- The conifers' wood meshes are uploaded twice. trees-broadleaf still puts them in its own buffers, 55 of the 105 archetypes there (50.4 MB for all 105, start-up log), and never draws them. Counted from the meshes at 6d547165, the second copy is 27.8 MB (516,418 vertices, 766,860 triangles). Train F9 has since given old stems more sides, so today it is more; not counted again.
- The sun maps are drawn again every frame. Conifers alone took 2.78 ms at 88 m in the Dive (e08097b9, L40S, before the second map). Keeping a map while nothing moves needs one owner who hears from every caster.

## Decision

1. **Now, no code:** the frame and the tree list are a contract, named in trees-broadleaf's Outputs. trees-broadleaf's passes run first and clear. Clients load, test depth with Greater (reversed Z), and write shade in the units of `trees_broadleaf.surface`. Changing any of this needs the owners of trees-conifer and shrubs. The mesh types are not part of it.
2. **Step 1, after the open merges:** the frame (ids, format, the textures, switch, sun matrices; about 60 lines) moves to a `plants` module in render-core, beside `vis::VIS_DEPTH` and `taau::MOTION`. The first client clears. All layers import it, none by string. Resource names and pixels stay the same.
3. **Step 2:** `ExtraTrees` carries what culling needs (height, crown, bound, stem feet) instead of meshes. The conifers own their mesh types, the second copy goes, and so do the needle cards in `broadleaf.slang` if the measured canopy (`STW_CANOPY_TILES`) no longer needs them.

Placement and culling of conifers stay in trees-broadleaf: the handover to the far stand depends on them (ADR 0026, point 3).

## Alternatives considered

| Option | Cost, and why not |
|---|---|
| Only publish the names | Nothing to build. Keeps the double upload, the string copies and a frame owned by one of its users. Good as point 1, not as the end. |
| Own surface and sun map per layer | 50 MB more per layer at 1080p (16.6 surface, 16.8 for each sun map), one more surface in the resolve and two more sun maps to read per receiver. Trees of two layers would shade each other only through both sets of maps. |
| Conifers back into trees-broadleaf's pass | One pass again, but its shader must learn the 16 byte shoot record, and a conifer change means editing another layer. Needle cards lost to shoots (ADR 0106). |
| Shared crate for placement, culling, detail levels and drawing (the end state ADR 0026 names) | Moves most of `pass.rs` (1,287 lines), which 77 unmerged branches change (counted 2026-12-25, 00:35). The three clients draw different records, so little drawing code would be shared. |

## Consequences

- Step 1 touches five layers and the app in one commit, so it needs a quiet moment between merges. No GPU cost is expected; not measured.
- render-core then knows that plants have a surface, as it already knows depth and motion.

## How we would know we were wrong

- Step 1 changes a pixel, or adds more than 0.05 ms on the reference machine.
- A client needs another surface format or sun map size. Then the frame is not shared, and the second alternative is the honest one.
