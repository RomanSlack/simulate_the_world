# Band 30 cm to 10 cm: what a standing person sees 2 to 30 m ahead

Lane band-30-10cm, 2026-12-25. **M** measured, **D** derived here, **E** estimate. "Merged" is the base of this branch
(e72d1570 plus terrain train T6). One pixel is about 1.1 mrad (1080 lines, 60 degrees), so a 20 cm stone is 9 px at 20 m
and drops under 3 px at about 60 m.

## 1. What draws here today (read from the code)

| Ground | Merged code | Kind | Size of it | Seen, fade |
|---|---|---|---|---|
| Rock | `geology/shaders/rockface.slang` rock_face, level 3 (0.25 m blocks) and 4 (0.0625 m) | real structure (planes, joints, steps), painted: normal, tone and a shadow line, no height in the depth buffer | step range 30 mm and 6 mm, joints up to 8 mm and 2 mm | fades from 4 to 2 footprints to its mean |
| Rock edge | `geology/shaders/rock.slang` outcrop_cover, 0.25 m cells | loose stones 0.1 to 0.25 m as a cover mask, flat | 0 mm | same |
| Talus | `terrain-micro/src/talus.rs` classes 2 and 3 (b axis 7 to 14 cm, 14 to 29 cm) | real stones, meshes that rest on each other | full height | shrink from 5 to 2.5 px |
| Alpine ground | `ecology/shaders/alpine.slang`, 12 cm blocks, noise at 0.125 m | blocks painted with normals | 0 mm | 0.22 to 0.65 footprint per cell |
| Soil | `ground-litter/shaders/steppe_floor.slang`: largest stone cell 7.3 cm, stones at most 4 cm; `materials` octaves 12.5 and 25 cm | **plain noise**: tone 7 % and a normal | 0 mm, **no stone over 4 cm** | noise 4 to 2 footprints |
| Turf | `grass/shaders/grass.slang` clumps, 15 cm lattice | real plants to 54 m; between them the soil above | plants | 54 m |

Waiting on branches:

| Branch | In this band | Kind |
|---|---|---|
| soil (ADR 0128, ed76b52a) | relief noise 0.25 and 0.125 m (`soil_gen.slang` n25, n12): 2 mm rms; stones on six lattices, the largest 7 to 12.5 cm; prints, cracks, mounds | real height, marched, to 56 m. **No stone over 12.5 cm, and the two largest classes are nearly invisible (section 3)** |
| boulders, boulders-b2 | same stone classes; talus only: `Supply` needs rock class 2 or higher, or a cliff above | real stones |
| rock-till `forms/till.rs` | 36 % of till under stones over 14 cm | not wired |
| rock-alluvial-fan `forms/alluvial_fan.rs` | cover per place on fans | not wired |

So the emptiest ground is **soil**: between the 4 cm chips (12 cm on the soil branch) and the first talus block there is nothing at all.

## 2. What is really there

Rock fragments in the surface horizon of the soils mapped here (SSURGO, 1,051 components, weighted by mapped area; M, summed here):

| Percent of volume | 2 to 5 mm | 5 to 75 mm | **75 to 250 mm** | 250 mm to 1 m |
|---|---|---|---|---|
| all soils | 3.1 | 9.6 | **5.9** | 1.5 |
| lake beds (23 % of the area) | 0.8 | 2.7 | 0.4 | 0.1 |
| alluvium (15 %) | 3.9 | 9.4 | 3.3 | 1.1 |
| colluvium and residuum (41 %) | 3.8 | 14.5 | **9.9** | 2.4 |
| stony colluvium (25 % stones or more, 205 components) | 4.3 | 17.4 | **13.4** | 3.3 |
| the last row per octave | 3.3 | 4.5 | **7.7** | 1.7 |

- 57 % of the colluvium has at least 5 % of its volume in stones over 75 mm. These sizes are **the peak** of the curve per octave.
- Volume stands for ground cover (Delesse: on a cut the area share equals the volume share, D). Checked: where the survey also counted
  the surface, cobbles cover 17 % against 14.6 % of the volume (41 components on colluvium, M). For stones over 250 mm the surface holds
  more than the soil: 7.2 % against 2.9 % (55 components, M).
- Cover by all stones over 5 mm grows with slope: 2.3 + 16.2 ln(slope in %) percent, R2 0.74, 61 plots, 40 % at 10 % and 62 % at 40 %
  slope (Simanton and Toy 1994, Catena 23, 213, fig. 2a; Walnut Gulch, Arizona, M; page image read).
- Talus: Weibull, median b axis 0.20 m, k 1.3 (Verdian 2021, in the terrain-micro README). Till: 36 % over 14 cm (rock-till, E).
- Roughness: no profile for Wasatch soil found. Lidar at 1 to 2 m: foothill 18 mm, fan 13 mm, steep mountain 47 mm rms (M,
  research/05). Carried down with each class's own slope of the spectrum (3.61, 3.09, 3.96) it gives, for 12.5 to 25 cm,
  **3.4, 4.2 and 6 mm** (D, an extrapolation over three octaves).
