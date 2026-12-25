# Wavelengths from 3 m to 1 m: where the survey ends

2026-12-25, band-3-1. The survey pages end at level 23 (1.0 to 1.2 m cells). Below that the engine
draws gradient noise. This is the handover.

**Result: there is a gap, not a bump, and it is on every ground.** Between 2 and 4 m the drawn ground has 0.65 to 0.8 of the
relief of the 0.5 m lidar on slopes and fans. `STW_SURVEY_FILL=1` closes it to 0.95 to 1.0 on steep ground and 0.75 to 0.96
below that. It is off by default because nobody has looked at it in the engine yet. **Bare rock keeps a gap from 1 to 2.8 m**
(0.5 to 0.7): it needs steps and blocks, not more noise.

## What draws here today

Merged code (`907550fa2`, swarm branch at `1e2b7bcb`). Distances are for 1080p at 60 degrees, about 935 px per radian,
computed from the code's own rules, not timed or rendered.

| Ground | What | Where | Kind | Size | Seen, and how it fades |
|---|---|---|---|---|---|
| All | Survey height, level 23, Catmull-Rom | `terrain/src/height.rs` `eval`, `terrain.slang` `cr_data` | measured, geometry | see table below | mesh cells of 4 px: level 23 from about 500 m |
| All | Noise octaves, lattice 1.2 m and finer | `height.rs` 160 to 180, `terrain.slang` 358 to 390 | plain noise, geometry | 39 mm RMS for the 1.2 m lattice at 35 degrees and steeper, 4 mm on flat ground (factor slope / 0.7, 0.1 to 1) | only from level 24, about 250 m; morphs out |
| Rock | Blocks of 1 m (level 2 of 6) and 4 m (level 1) | `geology/shaders/rockface.slang` `rf_level` | joint blocks, **shading only**: normal, a drawn shadow from a step of 0.15 m, tone 11% | 1 m, 4 m | 1 m blocks full to 0.25 m per pixel, gone at 0.5 m (about 230 to 470 m) |
| Rock | 2 m noise for warp, lichen, stain | `rockface.slang` `n2` | plain noise, colour | 2 m | full to 0.5 m per pixel, gone at 1 m |
| Talus | Blocks with b axis 1.15 to 2.3 m and 2.3 to 4.6 m (classes 6, 7) | `terrain-micro/src/talus.rs`, `talus.slang` | real structure, geometry with shadow | as named | from 0.6 m up they stay until 1.3 px |
| Soil | Nothing of its own | | **only the terrain noise** | | |
| Turf | Tussocks share a height over about 2 m; density patches start at 4.4 m | `grass/shaders/grass.slang` `place_cs`, `patch_f` | plant height, no ground relief | | near grass only |

Waiting on branches: `slopes` (`slope_cover.slang`: brush crowns of 2 to 3 m and tufts of about 1 m, in colour and
shading only), `soil` (`soil_gen.slang`: tilt from 4 m down, mounds, as relief), `boulders` and `boulders-b2`
(scree and deposits), `terrain-b` (joints as shading), `terrain-a` (rock pages at 0.5 m on three massifs).

**Geometry on one side, shading on the other.** The 1 m and 4 m rock blocks are shading only, at every distance: their shadow is the
one `rf_level` draws, and nothing else on the rock (a tree, a stone) receives it. The noise is geometry in the depth buffer, so it does cast
in the contact march of `lighting.sun`, which reaches 2 m (40 pixels when closer than about 47 m). A hollow of this band is about
1.2 m wide, so that is enough. The far march reads the pages and does not know the noise. Read in the code
(`apps/stw/src/engine.rs` 1149: no cascades; `lighting-gi/src/sun.rs` 176), not rendered.

## What reality has

RMS height per half octave, cm (Hann-windowed 2D spectrum, 128 m windows, 0.5 m lidar 2013), geometric
mean, and what the engine shows of it. Rock share from the geology field, slope from the lidar. "Test" windows
were not used for any choice. Tools: `layers/terrain/tools/band_handover.py` and `band_handover_fit.py`. First the real pages:

| Ground (test windows) | | 1 to 1.4 m | 1.4 to 2 | 2 to 2.8 | 2.8 to 4 | 4 to 5.7 | 5.7 to 8 |
|---|---|---|---|---|---|---|---|
| Rock, 2 | lidar, cm | 5.1 | 6.9 | 10.4 | 16.2 | 25.8 | 42.1 |
| | pages alone / with noise | 0.40 / 0.58 | 0.38 / 0.50 | 0.63 / 0.65 | 1.11 | 1.21 | 1.18 |
| Part rock, 2 | lidar, cm | 2.0 | 2.5 | 3.5 | 4.9 | 6.9 | 10.2 |
| | pages alone / with noise | 0.26 / 1.01 | 0.29 / 0.84 | 0.53 / 0.67 | 0.93 / 0.95 | 1.16 | 1.23 |
| Soil, 11 | lidar, cm | 1.8 | 2.4 | 3.5 | 5.1 | 7.2 | 10.1 |
| | pages alone / with noise | 0.31 / 1.19 | 0.29 / 0.91 | 0.55 / 0.74 | 0.99 / 1.01 | 1.23 / 1.24 | 1.27 |

Few windows lie where both the 0.5 m lidar and the level 23 pages exist (45, in three tiles; a gravel quarry left out): read the
rock rows as two places, not a class. The pages come from 2020 and 2023, the reference from 2013, and above 4 m they differ by
up to 27%. So the clean comparison uses one survey on both sides: the 0.5 m lidar averaged to 1.2 m cells stands in for the
pages, then the engine's rule. 92 test windows on natural ground, drawn / lidar:

| Ground (median slope in research 05) | lidar at 2 to 2.8 m, cm | 1 to 1.4 m | 1.4 to 2 | 2 to 2.8 | 2.8 to 4 | 4 to 5.7 | 5.7 to 8 |
|---|---|---|---|---|---|---|---|
| Steep mountain (35), 40 windows, today | 3.2 | 1.11 | 1.14 | **0.80** | **0.78** | 0.86 | 0.93 |
| with the fill below | | 1.12 | 1.16 | 0.95 | 1.01 | 1.00 | 0.97 |
| Foothill (22), 9, today | 2.2 | 0.99 | 1.04 | **0.74** | **0.76** | 0.86 | 0.93 |
| with the fill | | 0.99 | 1.05 | 0.87 | 0.96 | 0.96 | 0.97 |
| Alluvial fan (8), 25, today | 1.0 | 0.49 | 0.64 | **0.65** | **0.74** | 0.86 | 0.93 |
| with the fill | | 0.49 | 0.65 | 0.75 | 0.92 | 0.97 | 0.97 |
| Valley floor (2), 18, today | 0.8 | 0.32 | 0.42 | 0.53 | 0.71 | 0.85 | 0.93 |
| with the fill | | 0.32 | 0.43 | 0.58 | 0.80 | 0.94 | 0.98 |

- **Lidar floor.** On flat ground the 1 to 2 m octave holds about 1.0 cm of the instrument's own noise
  ([research 05](../05-wasatch-roughness-spectrum.md)). Fan and valley floor below 2 m are therefore upper limits: do not fill them to 1.
- **Talus** has no 0.5 m lidar here. On the sheet under the Sundial (E 441790, N 4494800, 1 m lidar) the noise already
  overshoots a smooth sheet (1.9 of the 1 m lidar at 2 to 2.8 m, 1.2 at 2.8 to 4 m; that product itself loses about
  30% of the 2 to 4 m octave), and the blocks come on top. Talus needs no filling.

## Why there is a gap

1. **The interpolation.** Mesh points lie halfway between page samples. There Catmull-Rom passes
   0.35 of a 2.8 m wave and 0.78 of a 4 m wave (derived: 9/8 cos(w/2) - 1/8 cos(3w/2), 1.2 m cells).
2. **The averages.** Even perfect pages, made here by averaging the 0.5 m lidar to 1.2 m, bring back 0.45 at 2 to 2.8 m
   and 0.7 at 2.8 to 4 m (measured, all grounds alike).
3. **The first noise lattice has 1.2 m cells**, so its power sits near 1.2 to 2 m. The next one up, 2.4 m, was left out as "in the data". It
   is only half in the data.

## Tried

- **A sharper cubic** (Keys a = -0.75, -1, and a cubic spline) instead of Catmull-Rom, on held-out lidar: 2 to 2.8 m rises
  from 0.45 only to 0.48, 0.52 and 0.50. a = -0.75 and -1 make the error larger on soil (34.5 mm to 43.9 and 64.7 mm)
  and add false waves of 1 to 1.4 m. The spline is a little better everywhere (32.9 mm) but needs prefiltered pages. Not worth it.

## The fix: one more octave where the survey ends

`Terrain::fill` (`height.rs`), its twins in `terrain.slang` (`cs_generate`) and `select.slang` (`refine_interval`), and the node
bounds in `select.rs`. On level 23 pages without finer pages the noise starts one lattice higher, 2.4 m instead of 1.2 m, at gain
**0.6** of the same amplitude law (49 mm RMS at 35 degrees and steeper). The gain was chosen on 30 fit windows of the real pages (RMS log error
over 1.4 to 4 m: 0.41 without, 0.27 at 0.6, 0.36 at 1.0); on the 15 test windows there it falls from 0.42 to 0.33. On those real pages the
soil goes from 0.74 to 0.98 at 2 to 2.8 m and from 1.01 to 1.15 at 2.8 to 4 m, a little too much, because the pages are already rougher than the reference.
band-30-10 found the same from its side: its `lacks(wave, 3 m)` gives 0.66 for a 3.2 m wave (its rule, my wavelength).

- **It appears earlier.** The lattice fits two mesh steps of level 23, so the octave is geometry from about 500 m, not 250 m, and morphs out like the others.
- **Mean height:** worst level 18 cell mean 0.6 mm over 15 windows. **Mean colour:** nothing in colour is touched.
- **GPU against CPU** (`terrain-metrics normal`, Twin Peaks, pod 4): heights within 0.007 mm at levels 23 to 32, parent surface within 0.07 mm, normals
  within 0.06 degrees, the same as without the fill. Node bounds still hold every sampled point (`node_bounds_contain_refined_surface`, the CPU side; their GPU twin compiles and was not compared).
- **Cost:** one more noise call per vertex, only when a level 23 or finer cluster is generated. Not timed.
- Off on `rock1` pages (level 24), which carry their own relief. Together with `lacks` on this noise it would count twice: use one of the two.

Test: `layers/terrain/tests/band_3_1.rs`. Its first version also asked waves of 4 and 8 m to stay within 25% of the 2013 lidar and failed
(1.29 and 1.35). The fill hardly touches those waves; the pages themselves are rougher than the 2013 survey there. It now asks that the fill leaves them alone.

## For the neighbours

- **Rock, 1 to 2.8 m, still missing** (test windows, lidar less drawn, in quadrature): 4.1 cm at 1 to 1.4 m, 6.0 at 1.4 to 2 m, 7.9 at 2 to 2.8 m, RMS. That is
  the room for ledges and blocks. Pages of level 23 cannot hold it: it needs level 24 and 25 pages or the generation shader.
- Raising the cap of the slope factor above 1 would add that height on steep rock as noise. Not done: noise stretched down a cliff is what `slope_filter` was made against.
- **band-1-03** owns 1 m down, **band-10-3** owns 4 m up. This band owns the 1 to 2 and 2 to 4 m octaves.

## Tried, continued

- **Reading the picture** (`band-3-1-01.jpg`, computed hillshade, not the engine): with the fill the soil has the lidar's grain size at last, but the lidar's grain
  runs in bands and small scarps and ours is even. The gap in amount is closed, the gap in form is not.
- Windows in the tile `quarry` were first counted as soil and turf. Taken out.
