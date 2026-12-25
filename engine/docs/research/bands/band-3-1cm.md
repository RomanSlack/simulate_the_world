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

**Rock.** Slope per octave at 1 to 2 cm, both directions together (D by band-10-1mm from the digitised joint profiles of Barton and Choubey 1977, M): rough aplite 0.135, granite 0.06 to 0.11, gneiss 0.05, slate 0.02. No quartzite is in that set; rough aplite stands for it (E). Pits of 6 to 24 mm where a pebble, nodule or grain fell out: no size count found, all their numbers are E.

**Stones and crumbs** (M: SSURGO surface horizons of the mapped area, weighted by component share; computed by this lane, ran). Stones, 1,037 horizons, volume by class, spread evenly over the octaves inside a survey class (that spread is an assumption; the survey has only 2-5, 5-75, 75-250 mm):

| Share of stones, 2 to 125 mm | 62-125 | 31-62 | **16-31** | **8-16** | 4-8 | 2-4 |
|---|---|---|---|---|---|---|
| survey | 0.19 | 0.14 | 0.14 | 0.14 | 0.17 | 0.21 |
| `soil_gen.slang` cov[] on soil ed76b52a9, asked cover, mean loam (D) | 0.05 | 0.08 | 0.16 | 0.25 | 0.26 | 0.20 |

band-30-10cm found with its CPU twin that `s_grains` shows less than the asked cover; its single patch (sinking fix, new cov[]) replaces the line this lane proposed.

Crumbs, structure size class of 913 of those horizons (NRCS chstruct: 60 % granular, 23 % platy, 15 % blocky), evenly over the octaves of a class:

| Share of peds, 1 to 32 mm | **16-32** | **8-16** | 4-8 | 2-4 | 1-2 |
|---|---|---|---|---|---|
| survey | 0.05 | 0.09 | 0.15 | 0.17 | 0.54 |
| `soil_gen.slang` cc[], asked, mean loam (D) | 0.06 | 0.12 | 0.18 | 0.34 | 0.29 |

So crumbs in this band are right within a third: nothing to do. The error lies below 4 mm (band-10-1mm, soil). Clay does not predict the class (peds over 10 mm: 14 % of peds at 10 to 20 % clay, 5 % at 20 to 30 %, 29 % at 30 to 40 %). Ploughed fields are coarser: Pullman clay loam has 16 % of its mass over 12.7 mm and 37 % over 6.4 mm, mean of five dates (M: Hagen, Skidmore, Fryrear 1987, Trans. ASAE 30(1), 162-165, table 1). No sieve data for soils of this area found.

**Turf.** Stones cover about 2.5 % in `steppe_floor.slang` (D) on every soil; the survey's horizons hold 9.6 % by volume at 5 to 75 mm (M, band-30-10cm). Litter hides part of it, how much is not known.

## 3. What was changed: rock (and talus)

`rockface.slang`: the noise cells of 3.1, 1.6 and 0.8 cm no longer slide away. Once resolved (`qz_w`, 4 to 2 footprints) they keep one size on the planet, scaled per rock type; larger cells slide as before. New `rf_pits`: at most one round pit per 3.1 cm cell, in groups, with its own shade. Mean tone kept. `STW_QZ_OFF=256` restores the old look.

| Slope inside block faces, 1 to 2 cm (ran, `tests/rock_band.rs`, the shader itself on the CPU) | 0.8 mm footprint | 2 mm |
|---|---|---|
| before | 0.073 | 0.133 |
| after, quartzite (measured 0.135) | 0.122 | 0.120 |
| after, limestone (0.053), granite (0.085), shale (0.02) | 0.060, 0.081, 0.029 | |

Mean luminance 1.3891 and 1.3899 against 1.3892 before. Shale's 0.029 is the edges of the drawn blocks. The same test passes on the merge with swarm/agree-rock (0.122, 0.121). Slope variance per axis of the two larger cells and the pits, for whoever mixes them into sub-pixel light: quartzite 0.0104, granite 0.0037, limestone 0.0021 (ran).

Cost (read, not timed): within about 8 m up to three more gradient noises and two hashes per rock pixel; beyond, nothing. Not seen in the engine: no app build was allowed. A shaded CPU close-up (48 cm wide, before and after) was looked at: faces read as weathered stone instead of flat panes, no grid visible.

Bands: band-10-1mm owns cells of 3.9 mm and below, band-10-3cm 6.2 cm and above.

## Tried

- 00:35 fade of the old loop (3 to 6 footprints) kept for the held cells, slope 0.10: 0.146 kneeling against 0.115 at 2 mm, still changing on approach. Rejected.
- 00:44 standard fade `qz_w`, slope 0.08, pit mean divided out: 0.122 and 0.120. Kept.
- 00:51 one factor per rock type from the joint profiles: within the margin of a quarter set beforehand. Kept.
- Clod size tied to clay: the survey shows no such relation. Not built.
