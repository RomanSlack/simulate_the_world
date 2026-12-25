---
id: wetland-0002
layer: wetland
title: Draw marsh plants from procgen-core seeds, not from the river's private hash
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 6 list of tools/gates.py
---
`src/field.rs` and `src/plants.rs` import `hash01` from `water-rivers` (`planform.rs`). The hash has nothing to do with rivers: it is an internal helper of the meander generator, and a change there would move every cattail. It also takes no layer id and no world seed, so another world would get the same marsh (hard rule 3 wants a function of address, layer seed and data). It is not documented as an output of `water-rivers` on purpose.

**Smallest fix**
1. Append `("wetland", <next free id>)` to `layers/procgen-core/src/layers.rs` (ADR 0015: append only; 30 was free on every swarm branch on 2026-12-25) and to the test that pins the pairs.
2. Add `stw-procgen-core` to `layers/wetland/Cargo.toml`. In `plants.rs` use `LayerSeed::new(world_seed, WETLAND, 1, 3).seed4(&[i as u32, j as u32, k as u32], stream)`: one call gives four numbers through `rand01`, so two calls replace the seven hashes per shoot. In `noise` (`field.rs`) use a two-word key of the lattice point.
3. Drop both `hash01` imports. `water-rivers` can then make it private (water-rivers-0035).

This rolls the marsh anew: other plants at other places, the same statistics.

**Acceptance**
- `tools/gates.py` no longer lists `hash01` for `wetland`; no copy of the hash is left in the layer.
- Over at least 1,000 tiles, shoots per m^2, share of dead shoots and mean height per kind change by less than 2%, and mean marsh and meadow cover of the field by less than 0.02.
- Same bytes from two builds of the field; `tests/river_level.rs` passes.
- `bench/wetland/poses.sh` before and after: no worse in a blind look at `marsh2` and `over`.
- Time to build the field and plants no more than 10% longer.

**Look at in the same pass (reasoned, not run):** `noise` turns its lattice with `sin_cos` of the seed, and `plants::build` compares a hash with a density made from that noise. The last bit of `sin_cos` may differ between maths libraries, so a shoot at the threshold may exist on one machine only. Exact integer rotations or a quantized density avoid it.
