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

## 2. What reality has

**Relief of rock.** The ten joint profiles of Barton and Choubey (1977), 96 mm long, digitised every 0.5 mm in appendix C of a University of Toronto thesis (Tatone) [1]. Numbers below: ran on that table (pod 6, `/root/l6/band-10-1mm/src/prof.py`); the slopes agree with the thesis' own tables 5.2 and 5.3. Rms in mm of block means of b minus block means of 2b along the line (wavelengths 2b to 4b):

| Profile, rock | b = 0.5 mm | 1 | 2 | 4 | 8 | rms slope at 0.5 mm steps |
|---|---|---|---|---|---|---|
| 1 slate, cleavage | 0.017 | 0.023 | 0.033 | 0.047 | 0.065 | 0.07 |
| 2 aplite, smooth | 0.029 | 0.042 | 0.054 | 0.070 | 0.078 | 0.11 |
| 3 gneiss, foliation | 0.032 | 0.056 | 0.093 | 0.135 | 0.160 | 0.13 |
| 4 granite, rough planar | 0.050 | 0.078 | 0.107 | 0.141 | 0.172 | 0.20 |
| 5 granite, rough planar | 0.049 | 0.082 | 0.130 | 0.200 | 0.323 | 0.20 |
| 7 aplite, rough undulating | 0.059 | 0.103 | 0.178 | 0.304 | 0.473 | 0.24 |
| 8 aplite, relief joint | 0.070 | 0.131 | 0.245 | 0.452 | 0.823 | 0.28 |

- Below 1 mm: three lab-scale granite fractures in the same thesis (table 6.5) steepen from 0.11 to 0.13 at 0.5 mm to 0.29 to 0.36 at 0.044 mm. So 0.14 to 0.22 of slope variance (both axes) lies under this band and can only be a lobe. **Derived**; scanner noise is in it, so an upper bound.
- Fresh breaks of granite and basalt have the same spectrum although their grains differ [2]: relief at this scale comes from breaking, the grains show mostly as colour.

**Colour.** Granite: mineral shares and colours of lane rock-granite (its groundmass grain of 4 mm is an estimate, bound: over 1 mm). Tintic Quartzite: described as fine to medium, medium, or fine to coarse grained, with quartz pebble bands ([3], [4]; from search extracts, not opened in full): 0.1 to 1 mm, so its sugar sits at the bottom edge of this band. Its grain contrast (standard deviation about 13%) is an estimate, as are limestone and argillite.

**Soil, crust, pores.** Not repeated here: lane soil's ADR 0128 and `soil_gen.slang` hold them.

## 3. What was added

`layers/geology/shaders/rock_grain.slang`, twin `src/rock_grain.rs`: three levels of cells (3.9, 1.95, 0.98 mm) in the rock's volume. A cell is a grain: mineral, height, own tilted face. Heights and slopes are continuous. Each rock type has its own relief and minerals. Hook in `rockface.slang` (rock and talus stones), only closer than 1.95 mm per pixel (about 1.8 m). Off: `STW_QZ_OFF=64` (the existing grain switch, which until now did nothing in `rock_face`).

| Test (`tests/rock_grain_cpu/run.sh`, seconds, no cargo) | Result |
|---|---|
| Relief against the granite joint it was **fitted** to (4), margin 10% | 0.053 / 0.075 / 0.102 mm against 0.050 / 0.078 / 0.107 |
| Against the granite joint it was **not** fitted to (5), margin 25% | +8 / -9 / **-22%**. The miss is at the 4 to 8 mm octave, where the coarser band leans in |
| Mean colour, every rock, footprints 0.2 mm to 1 m | within 1% |
| Mean height | within 3 micrometres |
| Slope variance drawn + left to the lobe | constant to 1e-5; the drawn part measured within 3% of the total |
| Diffuse light, near against plain face, averaged over view directions | within 2.0% |
| Highlight: sum over the grains drawn near against one wide lobe far away, 4 rocks x 6 geometries | ratio 0.91 to 1.08 |
| Precision (f32 position to integer cell) | 0.0002 units at 0.5 m, 0.002 at 8 m (a unit is 0.24 mm) |
| Whole `rock_face` with against without grains (`picture.sh`, one 0.5 m wall): mean brightness | quartzite +0.4 / +0.6 / +1.5%, granite +0.5 / +1.7 / **+3.4%** at 1 / 0.5 / 0.25 m; the last is over the 3% asked for |
| Shader against twin, 40,000 places | colour 5e-7, slope 4e-7 |

Every test was seen failing on a wrong value (8 mutations: amplitudes +40%, lobe share 1, broken window, wrong mineral share, 15.9 for 16, other stream, lost variance, wrong unit height).

Picture (the shader on the CPU, flat wall, not the live engine): `gallery/2026-12-25/band-10-1mm-02-rock-grains-cpu.jpg`. Before, the rock gets smoother the closer the eye comes; after, granite reads as granite at 1 m. 

**Seen in the live engine** (with band-3-1cm's relief; `gallery/2026-12-25/band-10-1mm-03-rock-1m-live.jpg`; one binary, `STW_QZ_OFF=320` against 0; build base 1e2b7bcb8 plus both lanes and the withdrawn `STW_SURVEY_FILL`, at 0):

| View | Result |
|---|---|
| Rock 1 m from the eye (`--stand 40.6563,-111.7722,60,-40 --eye 0.8 --fov 55`) | blind critic: new, "clearly", "reads as rough broken stone", old "plastic smooth". Limits it named: relief too even over all faces, "like hammered plaster"; no visible grain colour. Mean colour within 0.2% |
| owner-ground | blind critic: tie; there is no bare rock in that view |
| vv014 | 2.1% of pixels differ by more than 2 of 255; two runs of the same setting differ in 2.8% |

Most of the visible gain on this quartzite is the 1 to 3 cm relief: rms difference to the old picture 6.7 of 255 with it alone, 7.9 with the grains too. The grains' own gain should show closer up and on granite; neither has been rendered. `geology.material`: 0.54 to 0.81 ms at 1 m, 0.02 ms unchanged in owner-ground (shared GPU, RTX PRO 4500, indicative only).

The hook compiles in the merged `rock.slang` (`rock_material_main` 384 to 391 KB of SPIR-V) and, placed at the same line, in `terrain-b`'s version.

## 4. Answers to the questions in the brief

- **Who carries on below level 32?** The mesh stops earlier, at level 29 (19 mm). Below it only per-pixel shading: `rock_grain` on rock, lane soil's lattice on soil, blades on turf. Nobody needs level-32 addresses: rock counts in ECEF units of 2^-12 m, soil in 2^-11 m of a region plane. The rock's integers wrap after 1049 km without a seam.
- **Is the roughness at distance right?** `materials` gives 0.67 far and 0.60 near for everything. From the grains (fourth root of alpha squared): granite 0.66 far and 0.58 near, quartzite 0.69 and 0.66, limestone 0.66 and 0.64, argillite 0.60 and 0.59. Close enough that rock does not need its own channel yet; argillite is the only one clearly too dull. When it does: `rock_albedo.w` is only tested against 0.5, so 1 + roughness fits in it.
- `mat_eval` counts the slope variance of a half-faded octave as (1 - w)^2 instead of 1 - w^2, so up to half of one octave's variance is lost in the middle of a fade. In `rough` that is under 0.01: left alone.

## Tried

- Lobe from the full undrawn variance (alpha^2 = sum): granite highlights 12 to 31% too weak far away. The worn edges carry much of the variance but little of the highlight; 0.6 of it fits all four rocks.

## Not done

The cost on a GPU is only indicative (0.27 ms for both lanes at 1 m, see above). By count, per pixel: 8 cells (16 `pcg3d`, 8 `exp`) from 1.8 to 0.9 m, 16 to 0.45 m, 24 closer; nothing beyond 1.8 m. The six block levels take 48. Cleavage flashes (single feldspar faces that light up) need a roughness per pixel in the resolve. No quartzite, limestone or argillite surface has been measured at this scale here.

## Sources

1. Tatone, B. S. A., "Quantitative Characterization of Natural Rock Discontinuity Roughness In-situ and in the Laboratory", M.A.Sc. thesis, University of Toronto, tables 5.1 to 5.3 and 6.5, appendix C: https://utoronto.scholaris.ca/server/api/core/bitstreams/b7f5a4c6-ef36-4ea1-86aa-ac936ffc8c94/content
2. Persson and others 2005, On the nature of surface roughness, section 3.1: https://arxiv.org/pdf/cond-mat/0502419
3. USGS GQ-241 (Orem quadrangle): https://pubs.usgs.gov/gq/0241/report.pdf
4. UGS OFR-482: https://ugspub.nr.utah.gov/publications/open_file_reports/OFR-482.pdf
