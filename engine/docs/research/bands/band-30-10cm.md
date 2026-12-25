# Band 30 cm to 10 cm: what a standing person sees 2 to 30 m ahead

Lane band-30-10cm, 2026-12-25. **M** measured, **D** derived here, **E** estimate. "Merged" is the base of this branch
(e72d1570 plus terrain train T6). One pixel is about 1.1 mrad (1080 lines, 60 degrees), so a 20 cm stone is 9 px at 20 m
and drops under 3 px at about 60 m.

## 1. What draws here today (read from the code)

| Ground | Merged code | Kind | Size of it | Seen, fade |
|---|---|---|---|---|
| All | `terrain/src/height.rs` lattices of 0.3 and 0.15 m | **plain noise**, geometry | rms 9 and 4.3 mm at 35 degrees and steeper, down to a tenth on flat ground | mesh levels 26 and 27 on |
| Rock | `geology/shaders/rockface.slang` rock_face, level 3 (0.25 m blocks) and 4 (0.0625 m) | real structure (planes, joints, steps), painted: normal, tone and a shadow line, no height in the depth buffer | step range 30 mm and 6 mm, joints up to 8 mm and 2 mm | fades from 4 to 2 footprints to its mean |
| Rock edge | `geology/shaders/rock.slang` outcrop_cover, 0.25 m cells | loose stones 0.1 to 0.25 m as a cover mask, flat | 0 mm | same |
| Talus | `terrain-micro/src/talus.rs` classes 2 and 3 (b axis 7 to 14 cm, 14 to 29 cm) | real stones, meshes that rest on each other | full height | shrink from 5 to 2.5 px |
| Alpine ground | `ecology/shaders/alpine.slang`, 12 cm blocks, noise at 0.125 m | blocks painted with normals | 0 mm | 0.22 to 0.65 footprint per cell |
| Soil | `ground-litter/shaders/steppe_floor.slang`: largest stone cell 7.3 cm, stones at most 4 cm; `materials` octaves 12.5 and 25 cm | **plain noise**: tone 7 % and a normal | 0 mm of its own, **no stone over 4 cm** | noise 4 to 2 footprints |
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

## 3. The fix for soil: stones as the survey counts them

`layers/terrain-micro/src/cobbles.rs` is a CPU twin of the stones in the soil branch's `soil_gen.slang` (s_noise, s_grains, the stone loop; not
the clods, cracks, prints and litter). On stony colluvium (`stony` 0.62), mean of patches with all seven sizes drawn:

| Ground seen under stones, % | 250 | 125 | 62 | 31 | 16 | 8 | 4 mm | all |
|---|---|---|---|---|---|---|---|---|
| survey | 7.7 | 7.7 | 4.5 | 4.5 | 4.5 | 4.5 | 3.3 | 36.7 |
| soil branch now | **0** | **0.2** | 1.2 | 4.3 | 8.2 | 8.9 | 6.3 | 29.1 |
| with the patch | 7.3 | 7.6 | 4.4 | 3.8 | 4.0 | 3.7 | 3.1 | 33.9 |

The covers were fitted on that ground only. Elsewhere, all stones together, % of the ground (margin 20 %, set after a first look):

| | survey | soil branch now | patch |
|---|---|---|---|
| mean of all soils (`stony` 0.32) | 18.7 | 8.3 | 16.1 |
| lake beds (0.08) | 3.9 | **0.0** | 3.3, but cobbles twice too many (0.5 against 0.25 to 0.3 per class) |

band-3-1cm and bind-sorting propose other tables for the same line. Run in the same twin, seen covers from 125 mm down, stony ground: band-3-1cm
5.2 3.7 3.4 3.9 4.8 7.0, bind-sorting 3.1 4.8 4.5 3.4 1.5 0.1; on lake beds both show no stone at all, because of cause 1.

Three causes, all in `s_grains` and the stone loop:
1. `sh -= 1.3 * (1 - saturate((occ - u) * 7))` sinks a stone near the limit of its chance `occ`. For a rare class (`occ` under 1/7) that is
   every stone. Relative to `occ` it does what its comment says.
2. No class above 125 mm, and the cover table is weighted to grit.
3. A class too small to draw adds its full asked cover of clean stone colour; drawn stones are part buried, dusty and hide each other. So
   the soil **brightens by 26 %** (green 0.104 to 0.132) from a 1 mm to a 62 mm texel. With the factor 0.42: 2.5 %.

The patch is `band-30-10cm-soil.patch` beside this file, against soil ed76b52a (also applies to 715ae7b0): five lines in `soil_gen.slang` and `TOP` 0.09 to 0.16 m in
`soil.slang` (a 25 cm stone stands up to 0.12 m over a bed up to 0.045 m). It compiles to SPIR-V with slangc 2026.23.1. **Not run on a GPU, not
seen in the engine.** Bake: one more class, one more s_grains call of 12. March: starts 7 cm higher, a few more steps on grazing rays (E).
The relative margin also shows more of the rare 31 mm clods.

## 4. Neighbours agree

Tests in `cobbles.rs` (6, run on pod 8 in 29 s, all pass; four also show that the present values, or an unsunk bed, fail):

| Check | Margin | Now | Patch |
|---|---|---|---|
| seen cover per class against the survey | 25 % (the survey rounds to steps of 5 % volume) | 6 of 7 classes miss, all six by 70 % or more | none misses, worst 18 % |
| mean height over the bed | 1 mm | 0.2 | 0.7 (3.1 if the bed is not lowered) |
| mean colour, texels of 1 to 62 mm | 3 % | 26 % | 2.4 % |

Roughness: terrain's noise, soil's bed and the stones together, FFT with a Hann window as in research 05, rms in mm. The line is lidar at 1 to 2 m
carried down with each class's spectrum. Margin 3 dB (research 05's), chosen before the run.

| Ground (`stony`) | | **12.5 to 25 cm** | 25 to 50 cm | 0.5 to 1 m | 1 to 2 m |
|---|---|---|---|---|---|
| foothill (0.45) | line | **3.4** | 5.9 | 10.4 | 18.2 |
| | now | 2.5 (-2.8 dB) | 4.6 | 8.7 | 18.1 |
| | patch | **4.9 (+3.2 dB, a miss)** | 5.8 | 8.9 | 18.1 |
| | patch, terrain without its 0.15 m lattice | 4.6 (+2.7) | 5.6 | 8.8 | 18.1 |
| steep mountain (0.45) | line | **4.1** | 7.9 | 15.5 | 30.6 |
| | now / patch / without 0.15 m | 3.5 / 5.6 (+2.6) / 4.7 (+1.2) | 7.5 / 8.2 / 7.8 | 14.7 to 14.8 | 31.3 |
| fan (0.30) | line, partly instrument noise | **4.2** | 6.0 | 8.6 | 12.6 |
| | now / patch | 1.8 (-7.4) / 3.8 (-0.8) | 2.5 / 3.7 | 3.8 / 4.1 | 6.5 / 6.7 |

- The patch closes the gap on fans and steep ground. On the foothill it goes from 2.8 dB under to 3.2 dB over. On the stoniest ground (0.62) it is 4.5 dB
  over the line of the mean foothill, which holds fewer stones. The line itself is carried over three octaves, so the size count weighs more here.
- The test holds the 3 dB only for terrain without its 0.15 m lattice (`height.rs`, w = 6). That condition was added after the first result. It gains
  0.5 to 1.4 dB on slopes, nothing on fans: worth it only if terrain's owner is in that code anyway. Not proposed as a change here.
- **Above (band-1-03):** the terrain noise already sits on the line at 1 to 2 m on slopes, so no gap there. Their `fieldstones.rs` starts at 0.29 m, mine stop at 0.25 m.
- **Border with the blocks:** talus class 3 starts at 14 cm, class 4 at 29 cm. On soil the marched stones end at 25 cm; what follows is band-1-03's
  `fieldstones.rs` (not wired). The survey puts 1.7 % of the ground per octave under stones of 25 cm to 1 m on stony colluvium.
- **Below (band-10-3cm):** seen covers per class are the table above; the border octave (62 to 125 mm) is 7.7 % of the ground.

## 5. Talus: the Weibull curve against what is drawn

A flat copy of the slot, collision and overlap rules of `talus.rs` (classes 2 to 6, mean of four 12 m patches, no storeys, no slope), full small cover:

| Ground seen, % | 7 to 14 cm | 14 to 29 | 29 to 58 | **58 to 115** | over 115 |
|---|---|---|---|---|---|
| Weibull, d50 0.20 m, k 1.3 | 19.6 | 30.8 | 26.4 | 6.3 | 0.1 |
| `APRON` now (0.95 0.95 0.88 0.60 0.26) | 14.8 | 23.0 | 25.6 | **15.0** | **3.2** |
| `APRON` 0.95 0.95 0.82 0.23 0.01 | 17.1 | 28.4 | 28.5 | 4.7 | 0 |

Blocks of 0.6 to 1.2 m take 2.4 times their share and push out cobbles. scout-talusfans found the same from lidar (8 % over 1 m at the top, real: 0).

## 6. Tried

- Raising the table alone (0.15 for the two largest, absolute margin replaced): 5.8 and 4.3 % seen, under the survey; raised to 0.22 and 0.27.
- Unresolved factor 0.45: 62 mm texel 2 to 3 % too bright; 0.42 taken.
- Simanton and Toy's slope law is not in: `stony` is one number per soil unit. Next step: scale `stony` by (2.3 + 16.2 ln slope %) over its value at the unit's mean slope.
- First roughness check used the block-mean octaves of `landforms/site.rs`, and left out terrain's own noise. Block means leak: the tilt of a 2 m wave
  counts in every shorter octave. It showed +2.5 dB without any stones where the FFT shows -2.9. All roughness numbers above are from the FFT.

## 7. Same two faults in talus, scree and deposit

CPU copies on random points, nothing rendered: `band-30-10cm-talus/scree.py` (scree.slang 25 to 151), `band-30-10cm-talus/deposit.py`
(loose.slang, deposit.slang 76 to 126; its last part is the placement check). Lines: merged `521029e0`, boulders `acc665b5`, boulders-b2 `8229bb33`.
Light = sun 1 + sky 0.18, 33 degree slope, 0.00097 rad per pixel, against the same ground left smooth.

| # | Where | Trigger | Error | Smallest fix |
|---|---|---|---|---|
| 1 | `talus.rs:527` in all three, b2 also `:601`: ground read at level 25 at most | stones of 18 to 72 mm on slopes near 33 degrees, within 15 to 30 m | terrain draws to level 29; the left-out waves of 4 to 30 cm are 9 mm rms. 18 to 36 mm: 16 % wholly under, 36 % floating; 36 to 72 mm: 4 and 24 % | height only from level 28 for classes 0 to 3 (0 % under, 1.4 % floating) |
| 2 | `talus.slang:49`, merged: solids vanish, nothing takes over | full small cover, 15 m to 240 m | light 0.68 to 0.92 to 0.98 as classes go | boulders' scree halves it: 0.67 to 0.87 |
| 3 | boulders `scree.slang:125`: tilted faces lose light | sunlit cover 0.9, fades out at 1.7 to 2.1 km | 12 to 14 % darker than the ground beyond | tone x (1 + 0.23 tilt smoothstep(0.25, 0.6, n.s)): 0.99 to 1.01; widens the step to the solids (row 2) |
| 4 | boulders `scree.slang:150`: gain cut at 2 | grazing sun, n.s below about 0.4 | 6 to 16 % of pixels cut, mean light 4 to 24 points lower | tilt x (0.4 + 0.6 smoothstep(0, 0.4, n.s)): the loss falls to 0 to 5 points |
| 5 | boulders `scree.slang:114` (bind-sorting is right) | past 120 m on 0.13 m stones, past 400 m on 0.35 m | cells of 2 to 4 m at 500 m; tone contrast 1.5 x too high at 120 m, 5.4 x at 500 m, 7.6 x at 1 km (2.0 x and 2.8 x for 0.35 m) | `g *= saturate(3.6 * d50 / exp2(lw - 8.0))` |
| 6 | b2 `loose.slang:38`: own shade of unseen stones | 40 m to 320 m, high sun | light 0.63 to 0.86 (sun 40), 0.64 to 0.98 (sun 60 on the slope); fine at 30 degrees from behind | `0.24 + 0.18 / (1 + 1.6 rise)`: 0.60 to 0.75 at three suns, 20 to 640 m |
| 7 | b2 `deposit.slang:99, 124`: tone per 1.2 m cell | pixel over 1.2 m, past about 750 m | 11.5 % noise per pixel, not filtered (from the code, not run) | fade tone to 1 between 0.6 and 2.4 m per pixel where no stone is seen |
| 8 | `talus_pass.rs` `FAR_M` 3500: solids cut at full size | 2160 lines, or a 20 degree lens at 1080 | blocks of 4.6 to 9.2 m vanish at 3 to 8 px; at 1080 and 55 degrees 1.5 to 3 px | shrink over the last 15 % of `FAR_M` in `place()` |

Clean: relative burial (no size sinks more than another), the pixel limits in Rust and Slang, the mean tone of scree (1.000), b2's mean greys, the
3 bit block tone, rare classes of the deposit (seen). A stone's mean reflectance over its rock's:
0.99 on boulders, 1.08 merged before the 0.70 against 0.82 for joints, which boulders already fixed.

Small, not a row: 13 to 20 % of the deposit stones under 14 cm (3 to 13 % above) have no solid to become, because `build()` drops one of two that
touch and the shader does not. They vanish at 6 to 9 px.

Rows 3 and 4 were tested together, row 5 from the weights; none in the engine.

Not known: what the ground's measured colour is against the stone's rock colour at a given fan, so rows 2 and 3 are steps in light only. The solids in row 2 use the
deposit's stone outline, not the 80 meshes. Row 5's d50 is mine: 0.13 m small, 0.35 m blocks (scout-talusfans).
