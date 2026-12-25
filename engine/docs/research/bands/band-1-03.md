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
