---
id: materials-0011
layer: materials
title: Wet the steppe along the river that is drawn, not along the raw bake
status: open
owner:
branch:
claimed_at:
depends: []
metric: distance from the wet band of the land cover to the drawn Jordan (m, 0 expected)
---

## Goal

The steppe's wet ground follows the same river the water, wetland and grass layers use, and `materials` no longer opens the river files.

## Context (read in the code, not rendered)

- `layers/materials/src/lib.rs`, `load_cover` calls `Rivers::open(&stw_water_rivers::default_dir())` and wets the ground along those segments (35 m on each side of a brook, up to 350 m for the widest).
- `apps/stw/src/engine.rs` opens the same files and then calls `Rivers::naturalize` (unless `STW_WETLAND=0`). That removes every segment with a half width over 8.5 m, which is the Jordan, and puts the generated course in its place.
- So with `--rivers` the moist, shrubby band lies along the measured present-day Jordan while the water runs in the natural course. Without `--rivers` there is a wet band and no river.
- How far apart the two courses are has not been measured. Measure that first: if it stays well under the band's reach, this is only a layering fault.

## Smallest fix

1. `Materials::new` takes `rivers: Option<&Rivers>` and passes it to `load_cover`; the call to `Rivers::open` goes away. The segment loop stays as it is.
2. `apps/stw` passes `river_data` after `naturalize`. It is still in scope there: `open_rivers` consumes it later.

`grass` already gets its rivers from the app this way (`set_rivers`). swarm/fast-materials changes `load_cover` too: do this after it merges.

## Acceptance

- `git grep -n 'Rivers::open' -- layers/materials` finds nothing.
- Every generated Jordan point has moisture of at least 0.9 times the steppe share in the land cover texel under it.
- Before and after of one valley-floor view with `--rivers`; the view without it is checked too, since its wet bands disappear.
