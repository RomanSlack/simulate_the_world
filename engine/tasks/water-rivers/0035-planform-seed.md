---
id: water-rivers-0035
layer: water-rivers
title: Give the valley river's course a layer seed
status: open
owner:
branch:
claimed_at:
depends: [wetland-0002]
metric: rule 6 list of tools/gates.py
---
`src/planform.rs` draws bends, widths and oxbows from its own `hash01(a, b, stream)`. It takes neither the world seed nor a layer id, so every world gets the same river, although `procgen-core` publishes seeds for this (`water-rivers` is layer 15 in its table).

**Smallest fix:** once `wetland` no longer imports it, make `hash01` private and compute it from `LayerSeed::new(world_seed, 15, 1, 2).seed4(&[a as u32, b as u32], stream)` through `rand01`.

This changes the course, and with it banks, marsh and every plant kept out of the water. Do it together with another change that moves the river, not alone, and not before a release picture.

**Acceptance**
- Two world seeds give two courses; one seed gives the same course twice.
- For 20 seeds the README's guarantee holds that water never rises downstream, no two arms are closer than the neck limit, and `layers/wetland/tests/river_level.rs` passes.
- The default course is looked at from 500 m and from the bank before it becomes the default.
