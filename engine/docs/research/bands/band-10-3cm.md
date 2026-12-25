# Band 10 cm to 3 cm: gravel, crumbs, litter, spalls and cracks, 1 to 10 m from the eye

Lane band-10-3cm, 2026-12-25. **M** measured here, **R** read in the code, **D** derived, **E** estimate. "Merged" is the
base of this branch. One pixel is about 1.1 mrad: 5 cm is 45 px at 1 m, 4.5 px at 10 m, 1 px at 45 m. On level ground
seen from 1.7 m the footprint stretches along the view, so the change from drawn pieces to their mean falls at 4 to 16 m.

## 1. What draws here today

| Ground | Merged code | Kind | Size of it | How it fades |
|---|---|---|---|---|
| Rock | `geology/shaders/rockface.slang` level 4 (6.25 cm blocks), called at the end of `rock_face` | real structure, painted: tilt 0.20 rad, joint up to 2 mm, step shadow; no height in the depth buffer | step range 6 mm (1.7 mm rms, D) | 4 to 2 footprints, to a fixed 0.93 tone |
| Rock | same file, "granular relief": noise cells w = 3, 4 (3.1 and 6.2 cm) | plain noise that slides with distance; band-3-1cm now fixes w = 1 to 3 to the planet | slope 0.20 x noise | 2 octaves above the pixel only |
| Talus | `terrain-micro/src/talus.rs` classes 0 to 2 (b axis 1.8 to 14 cm) | real stones, meshes | full height | shrink from 5 to 2.5 px |
| Talus, `--micro` only (off by default) | `terrain-micro/shaders/micro.slang` octaves 12.5, 6.2, 3.1 cm (cover 0.48, 0.43, 0.33) | real stones, ray marched | 0.3 x size | tables per level keep albedo, sun and sky light (`src/tables.rs`): the one chain here that was built right |
| Soil under steppe | `ground-litter/shaders/steppe_floor.slang`: stones in 7.3 and 3.7 cm cells (3 to 4 cm at most), crust plates 7 cm, straw to 30 cm, one noise at 7 cm | real pieces, painted | 0 mm height; slope 0.14 rms from the 7 cm noise (M) | 0.1 to 0.6 footprint per cell. **It did not keep its mean: section 3** |
| Forest floor | `ground-litter/shaders/forest_floor.slang`: leaves in 3.7 and 7.3 cm cells | real pieces, painted | 0 mm, slope 0.37 rms (M) | same fault |
| Turf | `grass/shaders/grass.slang` blades; the two floors above show between them | real plants | plants | 54 m |
| All bare ground | `materials/src/lib.rs` octaves w = 3, 4 | plain noise: tone 6 %, slope 0.11 to 0.10 | 0 mm | 4 to 2 footprints, into roughness; but relief is also taken out above 32 footprints, so inside 1 m a 3 to 10 cm cell has no slope (R) |
| Terrain mesh | `terrain/shaders/terrain.slang` octaves | plain noise | 2.8 mm rms at 10 cm, 0.8 mm at 3 cm on 35 degrees, a tenth of it on level ground (D) | mesh level |

Waiting on branches: `soil` (ADR 0128, `soil_gen.slang`): marched height with stones, clods, cracks, prints. In this band
**1.24 mm rms on its mean soil, 1.09 on cracked clay, 1.22 on sandy loam (M)**. It fills the emptiest place, the height of
soil; I do not write a second one. `conifer-near` (needles, cones, twigs), `boulders-b2` (loose stones with the talus).

## 2. What is there in reality

- Rough joint faces, slope rms in both directions together at 31 mm steps: granite 0.04 to 0.08, aplite 0.12 (M by band-10-1mm
  from the ten Barton and Choubey profiles). Rock here: 0.20 rad tilt for its blocks, higher, but blocks are breaks, not one joint face.
- Soil height, rms per octave at 6 cm: 0.8 mm foothill, 1.4 mm fan, 1.2 mm steep ground (D: the 1 to 2 m lidar numbers of
  research/05 carried down with their own spectral slopes, through band-30-10cm's 12.5 to 25 cm values; five octaves of extrapolation,
  so only the order of size). The soil branch has 0.95 mm per octave: right.
- Old grass litter 0.153 / 0.115 / 0.078, dry valley soil 0.236 / 0.186 / 0.134 (measured-optics.md). The steppe floor's near mean
  is 0.167 / 0.120 / 0.077 (M): between the two and close to litter. Its far mean was 0.206 / 0.154 / 0.095.

## 3. The chain: does a pixel show the mean of the ground it covers?

`tools/bands/chain.sh` compiles the shipped shader for the CPU (slangc -target cpp), asks it for thousands of places at one
footprint and compares with the mean of 144 samples of 0.9 mm inside the same footprints. Exit 1 past 3 %. Sun at 45 degrees.
Light over truth, 3,000 places before and 1,500 after (M):

| Footprint | steppe before | after | under a tuft before | after | forest before | after |
|---|---|---|---|---|---|---|
| 4 mm | 1.00 | 1.00 | 0.96 | 0.99 | 1.02 | 0.99 |
| 8 mm | 1.19 | 0.98 | 1.25 | 0.98 | 1.04 | 0.98 |
| 16 mm | 1.31 | 0.99 | 1.48 | 1.00 | 1.14 | 0.99 |
| 32 mm | 1.34 | 1.02 | 1.51 | 1.01 | 1.37 | 1.00 |
| 126 mm | 1.34 | 1.02 | 1.51 | 1.02 | 1.47 | 1.00 |

So the open ground got a third to a half brighter in a ring a few metres from the feet. The contrast between neighbouring
pixels went wrong with it: at 45 mm steppe 0.09 of the mean against 0.22 in truth, now 0.22; place by place r 0.54, now 0.85.
Causes, each fixed in place, `FLOOR_MEAN 0` gives the old look:
1. **Straw.** Drawn straws cover about 4 % of open steppe (area of the drawn shapes, D); their far stand-in covered 35 %.
2. **Straw tone.** `1 - .18 |y| / w` has no upper bound: a pixel wider than a thin straw got a darkened, even negative colour.
3. **Shade.** The dark gaps between leaves (light 0.57 of open) and beside straws went to 1.
4. **Facets.** Slopes too small to draw took 4 to 5 % of the light, then gave it back. `open` now keeps that loss.
5. **Lumps.** The threshold for dark crust narrowed as the 7 cm lumps faded, so crust went missing.

Not fixed: forest contrast at 22 to 45 mm (0.36 and 0.25 against 0.53 and 0.40): leaves fade at 0.22 to 0.6 of their cell
and could stay to about 1. That is nine more hashes per layer in that ring, so it needs a timing run.
Which end is right? The near one: it follows the photographs at the feet, and its mean is that of old grass litter (section 2).
**No picture was made** (no builds allowed in this wave): the far steppe and forest ground gets 25 to 35 % darker wherever it shows
between plants, and the canopy's colour was tuned (`CANOPY_CAL`) with the bright ground under it. That needs a look and a blind verdict.

Rock, same tool (`chain.sh 800 rock`, 45 degree quartzite): within 1.3 % up to 16 mm, 4.6 % low at 32 mm, 7 % low at 126 mm, 24 % low
at 16 m. Cause: each level leaves a tone of 0.93 when it fades, and what it really leaves is 0.96 to 0.98 for the 1 m, 25 cm and 6 cm levels.
swarm/agree-rock found the same on its own (0.986, plus the facets) and fixed it. Nothing to add.
