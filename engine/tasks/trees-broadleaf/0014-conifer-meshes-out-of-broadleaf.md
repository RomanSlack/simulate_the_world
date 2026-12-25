---
id: trees-broadleaf-0014
layer: trees-broadleaf
title: Extra trees hand over culling numbers, not meshes (ADR 0310, step 2)
status: deferred
owner:
branch:
claimed_at:
depends: [ADR 0310 accepted]
metric: trees-broadleaf vertex and index memory (MB in the start-up log)
---

## Goal

`trees-conifer` no longer uses `trees_broadleaf::grow`, and trees-broadleaf no longer uploads conifer meshes that it never draws.

## Context

Since ADR 0106 the conifers draw their own wood and needles (`stand/src/shoots.rs`). `ExtraTrees::archetypes` still carries full `Archetype` meshes. `TreesBroadleaf::new` puts them in its own vertex and index buffers, and `set_frame` skips them when it builds the draws. ADR 0310 gives the size: 18.7 MB.

What trees-broadleaf still needs per archetype: `height_m`, `species`, `crown_r`, `bound_r`, and the stem feet that `flare_roots` reads from `bark[0]` for `root_contacts`.

## Acceptance

- `git grep 'stw_trees_broadleaf::grow' -- layers/trees-conifer/stand/src` finds nothing.
- The start-up log's MB fall by the conifers' share.
- One near conifer view and one alpine view with tree islands are bit-identical before and after.

## Notes

- `near::grow_conifer` and `near::library()` build needle cards only for `examples/conifer_dump.rs` and the tests in `near.rs`. Decide whether they stay.
- The measured canopy replay (`STW_CANOPY_TILES`) scales crown widths in `Inst::rot`, but `ExtInst::rot` is pushed without that width. Its near conifers have therefore had no measured width since ADR 0106 (read in the code, not rendered). Pass the width on or drop it, on purpose.
