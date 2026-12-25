# Band 1 cm to 1 mm: what draws, what reality has, what was added

Lane band-10-1mm, 2026-12-25. **read** = from the code named, **ran** = a test or script of this lane, **measured** = a source gives it, **estimate** = judgement.

## 1. What draws in this band today

One pixel covers 1.07 mm at 1 m (60 degree view, 1080 lines; materials README). With the prefilter of ADR 0010 (a cell of size c fades in from 2 to 4 footprints) cells of 8, 4, 2 and 1 mm are whole closer than about 1.9, 0.9, 0.5 and 0.2 m.

A gradient-noise cell is not a wavelength: `gnoise3` with a 7.8 mm cell has most of its power near 1 to 2 cells, 8 to 16 mm. That is already the band above.

| Ground | On the swarm branch (1e2b7bcb8) | On branches, not merged |
|---|---|---|
| **Terrain mesh** (all grounds) | Nothing. The live selection stops at level 29 (`gpu_select.rs:713`, `select.rs:89`: `max_level: 29`), about 19 mm per cell, not level 32. The mesh ends a full octave above this band | none |
| **Rock** | **Nothing under 7.8 mm.** `rockface.slang`: finest block level 6 cm; two sliding octaves of soft noise "just above the pixel", cut at `lw >= 1.0` (7.8 mm cell). Closer than about 0.8 m the sliding pair runs off the end of the table and the grain fades OUT on approach: weight 1 at a 1.3 mm footprint, 0.3 at 0.8 mm. Plain noise, the same for every rock type | `terrain-b` d63fb8670: the pair becomes flat chips, same cut at 7.8 mm. `rock-granite`: `fresh()` gives the mineral colour of 4 mm crystals on the CPU, no relief, not wired |
| **Talus** (`talus.slang` stones) | As rock: the stones take `rock_face(stone = true)`. The mesh gives the big faces only | none |
| **Talus, `--micro`** (off by default, one place) | Real: grains as geometry, plus value noise from 32 mm to 0.5 mm as tone and relief (`micro.slang` `rock_tex`) | none |
| **Soil** | `materials.slang` `mat_eval`: gradient noise down to the 7.8 mm cell, tone 0.06 per octave, slope 0.15 rad. Under that: statistics only (roughness) | `soil` ed76b52a9: **real structure**: stones to 2 mm, crumbs, pores, biological crust, grains on a 0.49 mm lattice (`soil_gen.slang`) |
| **Turf** | Real: blades (2 to 4 mm wide) are geometry near the eye; the ground between them is the soil row, thatch is colour only | `soil`: the ground between |

Roughness: `materials.albedo.a` = sqrt(0.6^2 + slope variance of the dropped octaves), one value for all grounds. The rock pass writes none, so rock is lit with the soil's number (`app.slang:763`, `:1047`).

**Emptiest: rock (and with it talus).** Soil is well covered by its own lane.
