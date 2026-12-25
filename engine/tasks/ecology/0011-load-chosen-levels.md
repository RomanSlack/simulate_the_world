---
id: ecology-0011
layer: ecology
title: Load chosen field levels through CommunityField instead of opening its page files
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 6 names in tools/gates.py for ecology (PageSet)
---

## Goal

No other layer builds the path of an ecology page file or parses one.

## Context

Two layers do it today, because `CommunityField::load` reads every level (2 GB for the full field, by the comment in `grass`):

- `layers/materials/src/lib.rs`, `load_cover`: `CommunityField::default_dir().join("S18.pages")`, then `PageSet::read`.
- `layers/grass/src/lib.rs`, `load_field`: levels 14 and 19 the same way. `tools/gates.py` does not report this one, because it only looks at the last name of a path (`read`).

File names, levels on disk and page format are ecology's internals. A new field version or a check on loading (swarm/bundle-fixes adds one to `CommunityField::load`) would miss both.

## Smallest fix

1. `CommunityField::load_levels(dir: &Path, levels: &[u8]) -> std::io::Result<CommunityField>`: the state pages of these levels and the cover table; an error that names the file if one is missing.
2. `grass::load_field` becomes one call with levels 14 and 19.
3. `landcover::land_cover` takes `&CommunityField` (its level 18) instead of `&PageSet`; `materials` calls `load_levels(dir, &[18])`.

swarm/fast-materials rewrites the inside of `land_cover` and `load_cover`: do this after it merges.

## Acceptance

- `git grep -n 'PageSet\|\.pages"' -- layers/grass/src layers/materials/src` finds nothing outside tests.
- `LandCover::rgba` and the grass anchor planes are byte-identical before and after.
- `cargo test` passes for stw-ecology, stw-grass and stw-materials; start-up time no worse.
