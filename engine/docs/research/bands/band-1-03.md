# Band 1 m to 0.3 m: blocks, joint steps, tussocks

Lane band-1-03, 2026-12-25. **M** measured, **D** derived here, **E** estimate. "Merged" is the base of this branch (907550fa2).
One pixel is about 1.1 mrad (1080 lines, 60 degrees): a 0.5 m block is 9 px at 50 m and 2 px at 230 m.

## 1. What draws here today (read from the code)

| Ground | Merged code | Kind | Size of it | Seen, fade |
|---|---|---|---|---|
| All | `terrain/src/height.rs` `eval`, `terrain.slang` `cs_generate`: noise lattices of 1.2, 0.6 and 0.3 m | **plain noise**, geometry | RMS 39, 19 and 9 mm at 35 degrees and steeper, down to a tenth of that on flat ground; none of it depends on the kind of ground | from mesh level 24 and finer, morphs out |
| Rock | `geology/shaders/rockface.slang` `rf_level` 2 (1 m blocks) and 3 (0.25 m) | **real structure** (joints, steps, tilted faces), but painted: normal, tone, crack, drawn shadow. No height in the depth buffer | step range 150 mm and 30 mm (RMS 43 and 9 mm), joints up to 45 and 8 mm, times 0.45 to 1 on quiet slabs | full above 4 pixels per block, gone at 2 |
| Rock edge | `rock.slang` `outcrop_cover`, 0.5 m cells bare or buried as a whole | real structure, a mask | 0 mm | same |
| Talus | `terrain-micro/src/talus.rs` classes 4 and 5 (b axis 0.29 to 0.58 and 0.58 to 1.15 m) | **real blocks**, meshes resting on each other | full height | to about 2.5 px |
| Soil | the terrain noise; `materials` octaves of 0.5 and 1 m (tone 7%, normal, no height) | **plain noise only. No stone between 4 cm and 1.15 m unless a cliff stands above** | see first row | `materials` relief only from 16 to 32 footprints down |
| Turf | `grass.slang`: 4 clumps per 0.15 m lattice cell; terrain noise below | real plants; **no ground form belongs to them** (tussocks stand on noise) | plants; ground as first row | 54 m |

Waiting on branches:

| Branch | In this band | Kind |
|---|---|---|
| soil (ed76b52a) | `soil_gen.slang` n1m and n50: 4.9 and 3.2 mm RMS (D from the noise's own RMS), gopher mounds 5 cm high and 0.3 to 0.6 m wide in 30% of 8 m cells, trails 24 mm deep | noise plus real forms, marched height, to 56 m |
| terrain-b, scout-fracture | joint network, levels of 1.6 m and 0.42 m; terrain-b keeps the 1 m and 0.25 m cells inside its 1.6 m blocks | painted |
| cliffs (eddc51d1) | rock steps as geometry on walls | real height |
| boulders, boulders-b2 | classes 4 and 5 only where rock can fall from | real blocks |
| slopes | `slope_cover.slang` "tufts of about 1 m": lattice of 2 m, so blobs of 2 to 4 m, painted | noise, colour |
| form-* | **nothing**: form-sum writes pages of level 23 at the finest (1.2 m cells). What a generator draws between 2.4 and 0.5 m cannot reach the picture | |

## 2. What is really there

RMS height per octave of wavelength, mm. Lidar: 0.5 m survey of 2013, 28 to 40 windows of 128 m per class. "Engine" is the rule of
`height.rs` laid on the same ground averaged to 1.19 m cells (one run, geometric means; `band.py`, a copy of the rule in Python).

| Class (median slope) | lidar 1 to 2 m (M) | engine 1 to 2 m | carried down to 0.5 to 1 m (D) | engine 0.5 to 1 m | engine / target |
|---|---|---|---|---|---|
| steep mountain (35 deg) | 30.6 | 29.6 | 15.5 | 14.0 | 0.90 |
| foothill (22 deg) | 18.2 | 19.2 | 10.4 | 9.5 | 0.91 |
| alluvial fan (7 deg) | 12.6, partly instrument noise | 7.4 | at most 8.6 | 3.5 | at least 0.41 |
| valley floor (2 deg) | 10.2, mostly instrument noise | 3.5 | at most 6.8 | 1.6 | at least 0.24 |
| bare rock (2 windows of band-3-1) | 86 | about 46 | 44 | 14 as height, 43 painted (1 m blocks) | 0.3 as height, 1.0 painted |

- Carried down with each class's own spectrum from 1 to 4 m ([research 05](../05-wasatch-roughness-spectrum.md): beta 3.96, 3.61, 3.09, 2.16, so a factor
  0.51, 0.57, 0.69 and 0.96 per octave). Research 05 allows this for steep rock and talus down to about 5 cm. On soil it is only an extrapolation, on flat ground
  it carries the instrument's noise down, so it is an upper limit.
- **Independent check on soil:** steep sagebrush rangeland (41% slope, 22 degrees), random roughness **21.1 mm** with plants and
  litter, **10.8 mm** after fire (Moffet, Pierson and Spaeth 2007, RMRS-P-47, 79; M, table read; plot size and pin spacing not in the part that could be read).
  The engine's foothill octaves below 2 m add up to about 22 mm.
- **Stones of 0.25 to 1 m on soil:** 2.4% of the volume of colluvium, 3.3% where it is stony, 0.1% in lake beds, 1.1% in alluvium; where the survey counted the surface,
  7.2% of the ground (SSURGO, summed by band-30-10cm, 55 components; M). The engine has none.
- **Tussocks:** soil under semi-arid grasses stands 3 to 7 cm above the gaps (a search extract, the paper was not opened: treat as E).
- **Rock:** natural fault surfaces are self-affine with H 0.6 to 0.8 (Candela and others 2009, arXiv 0810.1109, read). That is one parting plane. An outcrop
  is many of them with steps between, which is why the lidar shows ten times more.

**So:** the noise has the right height on slopes. What is missing is form. Soil is the emptiest ground: real stones of this size are not there at all.

## 3. The fix: stones that lie in soil

`layers/terrain-micro/src/fieldstones.rs`: chance per lattice cell for `talus.rs` classes 4 and 5 (b axis 0.29 to 1.15 m) from the survey's stoniness.
Cover 2.3% and 0.95% of the ground at stoniness 0.62 (D: the survey's 3.3% split along its falling curve), about half sunk, standing 0.3 of the b axis (E).

**In `talus.rs`** (owner: boulders; sent as a patch against its acc665b5a, `/data/stw/swarm/live/band-1-03-fieldstones.patch`): `slot` takes the larger of the fall chance and `chance()`,
`tile` no longer returns early where there is soil, `settle` sinks these stones 35 to 65% and never leans them. Off until `Talus::with_soil` is called; nobody calls it yet.
Crate tests on pod 8 (debug, CPU): 10 of 10. Through the real placement code, level soil at stoniness 0.62 gets 9704 stones covering **3.24%** (survey 3.3%), none without the soil closure.
The first version gave 4.58% and failed: cube cells differ in area over the planet, so the chance now takes the cell's real area.
`SoilMap::at` returns stoniness 0.32 off its map: whoever wires this must return 0 there and on water.

RMS height, mm, on a foothill slope of 0.40 with average colluvium (stoniness 0.45). A CPU model, not the engine. Run before the outline factor went from 1.02 to 1.06; rerunning stones and noise alone moved no octave by more than 0.2 mm. Margin 3 dB (research 05's amplitude tolerance), set before the first run.

| Wavelength | target | terrain noise | + soil branch and cobbles of band-30-10cm | + field stones | miss |
|---|---|---|---|---|---|
| 0.25 to 0.5 m | 5.9 | 4.1 | 6.3 | 8.1 | +2.8 dB |
| 0.5 to 1 m | 10.4 | 8.7 | 9.5 | 13.8 | +2.5 dB |
| 1 to 2 m | 18.2 (M) | 18.0 | 18.6 | 22.5 | +1.8 dB |

- On **stony** colluvium (0.62) it is 9.2, 15.4 and 24.7 mm: +3.9, +3.4 and +2.7 dB. **That misses the margin**, though the target is for average ground, so stonier ground should lie above it.
- Stones, cobbles and the soil's own noise alone, without terrain's, give 7.0, 10.9 and 13.2 mm: +1.5 and +0.4 dB of the target below 1 m. **Terrain's 0.6 and 0.3 m lattices
  were standing in for stones.** Where stones and soil relief are drawn, those two could go; the 1.2 m lattice must stay. Terrain does not know the ground, so this is not done.
- Mean height rises by 3.3 to 4.5 mm (margin 5). Mean colour: quartzite stones on stony colluvium make the ground 3.2% brighter, over the 3% margin; `between()` takes it back to 0.
- Not double: joint blocks on rock (painted) and the noise (14 mm) under them; talus blocks (100 to 300 mm RMS below 1.5 m, scout-talusfans) and the noise.

Picture (14 x 14 m, model: noise, soil and cobbles, then with field stones): `/home/roman/stw-swarm-scratch/live6/band-1-03-01.jpg`. The picture caught an error the numbers
hid: a first mix filled every hollow of the soil up to 0. Fixed before these figures. The model's stones are smooth ovals; `talus.rs` draws angular ones.

## 4. Shared numbers with the neighbours

Soil on a 22 degree slope, mm per octave: 1 to 2 m **18.2**, 0.5 to 1 m **10.4**, 0.25 to 0.5 m **5.9**, 12.5 to 25 cm **3.4**. Steep rock and soil together: 30.6, 15.5, 7.9, 4.0.
band-3-1 owns 1 to 2 m, this lane 0.25 to 1 m, band-30-10cm stones up to 0.25 m.

## Tried

- 2026-12-25: idea that the noise is 4 dB too quiet, because lattice noise has its power at 1 to 2 cells (65%) and `octave_amp` takes the cell for the wavelength. **Wrong on slopes**: laid on real
  ground the engine has 0.97 to 1.06 of the lidar at 1 to 2 m. The higher factor (1.65) would overshoot foothills by 70%. Kept as it is.
- Tussock mounds (3 to 7 cm) under grass clumps: not started. The clumps live on the cube lattice, the soil relief on a plane lattice; it needs one shared address first.

## Best next step

Apply the patch, wire `with_soil` to the soil branch's `SoilMap` (0 on water and off the map) and look at a foothill at 10 to 60 m. Then rock: 44 mm of real relief at 0.5 to 1 m is only painted; the `cliffs` lane has geometry for it.
