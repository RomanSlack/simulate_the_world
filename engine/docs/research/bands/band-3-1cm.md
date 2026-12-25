# Band 3 cm to 1 cm: pebbles, crumbs, twigs, pits, seen kneeling

Lane band-3-1cm, 2026-12-25, hash stream 39. **M** measured by the source named, **ran** = computed or run by this lane, **D** derived, **E** estimate. "Merged" is 907550fa2 (swarm branch with terrain train T6).

One pixel covers 0.9 mm at 0.8 m (60 degrees, 1080 lines), so a 2 cm pebble is 22 px kneeling, 11 px standing and 3 px at 6 m. With ADR 0010 (2 to 4 footprints) this band is whole within about 2.5 to 7 m.

## 1. What draws here today

| Ground | Merged code | Kind | Amplitude | Seen, fade |
|---|---|---|---|---|
| Rock | `geology/shaders/rockface.slang:277-296`: two octaves of noise that slide with the footprint, cells 3 to 12 footprints, cut at 7.8 mm. The finest real level is the 6 cm block (line 274) | **plain noise, and it leaves on approach**: at a 0.8 mm footprint only the 7.8 mm cell is left, at weight 0.3 | slope 0.24 rms at 3 mm footprint, 0.19 at 0.8 mm (ran, 1 to 3 cm, section 3). The 0.19 is the edges of the 6 and 25 cm blocks; inside a block face there is nearly nothing | 0.8 to 6 m; weakest under 1 m |
| Rock colour | same file, lichen crust: finest noise 12.5 cm plus the sliding pair | noise edge | tone 0.07 to 0.09 rms (ran) | as above |
| Talus stones | `terrain-micro/shaders/talus.slang` gives the big faces, then `rock_face(stone)`: as rock | plain noise | slope 0.18 to 0.23 (ran) | as above |
| Talus `--micro` (off by default) | `terrain-micro/src/recipe.rs:108-109`: broken rock 31 and 16 mm, cover 0.33 and 0.20 | real geometry, marched | about 0.3 of the size | 4 px and up |
| Soil | `materials.slang` octaves down to 7.8 mm; `app.slang:830-850` `chip_plane` at 2.2 cm in gaps of the grass | plain noise | tone 0.06 per octave | 4 to 2 footprints |
| Turf | `ground-litter/shaders/steppe_floor.slang:201-204`: angular stones 15 to 40, 7 to 20 and 4 to 10 mm, straw 1 to 30 cm; `duff.slang` shards under trees; leaves `forest_floor.slang` | **real structure**, painted: normal and shadow, no height. Same share on every soil: about 2.5 % stones (D) | 0 mm | straw to 4.5 units of 2.3 mm |
| Terrain mesh | ends at level 29, about 19 mm a cell | nothing | 0 | |

Waiting on branches:

| Branch | In this band | Kind |
|---|---|---|
| soil ed76b52a9 (ADR 0128) | `soil_gen.slang`: stones 31, 16, 8 mm, crumbs 31, 16, 8 mm, straw, twigs, cracks, prints, relief noise 3.1 and 1.6 cm | real height, marched to 56 m |
| moss-b 19064f73c (`crust.slang`) | round lichen thalli with rims, moss cushions | real outlines with height |
| terrain-b d63fb8670 | the sliding pair becomes flat chips | real form, same sliding |
| deadwood 7831f3730 | fallen twigs and branches | geometry |

**Emptiest: rock, and talus with it.** Soil, turf and lichen edges have an owner and a real form.

## 2. What is really there

(sizes: section 4)

