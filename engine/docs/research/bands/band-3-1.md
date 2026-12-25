# Wavelengths from 3 m to 1 m: where the survey ends

2026-12-25, band-3-1. The survey pages end at level 23 (1.0 to 1.2 m cells). Below that the engine
draws gradient noise. This is the handover.

**Result: there is a gap, not a bump, and it is on every ground.** Between 1.4 and 2.8 m the drawn
ground has 0.5 to 0.8 of the relief of the 0.5 m lidar (steep rock 0.5 to 0.65). From 4 m up it fits.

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

**Geometry on one side, shading on the other.** The 1 m and 4 m rock blocks exist only as shading at every
distance, so their shadow is the drawn one of `rf_level`, in the right place only for the blocks themselves.
The noise octaves are geometry, but the sun march reads pages, so they never cast a shadow in it (read in the
code, not rendered). At 35 degrees they tilt the ground by about 12 degrees RMS: that costs shadows only
when the sun is low.

## What reality has

RMS height per half octave, cm (Hann-windowed 2D spectrum, 128 m windows, 0.5 m lidar 2013), geometric
mean, and what the engine shows of it. Rock share from the geology field, slope from the lidar. "Test" windows
were not used for any choice. Tool: `layers/terrain/tools/band_handover.py`.

| Ground (test windows) | | 1 to 1.4 m | 1.4 to 2 | 2 to 2.8 | 2.8 to 4 | 4 to 5.7 | 5.7 to 8 |
|---|---|---|---|---|---|---|---|
| Rock, 2 | lidar, cm | 5.1 | 6.9 | 10.4 | 16.2 | 25.8 | 42.1 |
| | pages alone / with noise | 0.40 / 0.58 | 0.38 / 0.50 | 0.63 / 0.65 | 1.11 | 1.21 | 1.18 |
| Part rock, 2 | lidar, cm | 2.0 | 2.5 | 3.5 | 4.9 | 6.9 | 10.2 |
| | pages alone / with noise | 0.26 / 1.01 | 0.29 / 0.84 | 0.53 / 0.67 | 0.93 / 0.95 | 1.16 | 1.23 |
| Soil, 15 | lidar, cm | 1.7 | 2.3 | 3.3 | 5.0 | 7.2 | 10.4 |
| | pages alone / with noise | 0.24 / 1.07 | 0.21 / 0.82 | 0.42 / 0.65 | 0.69 / 0.88 | 0.87 / 1.09 | 0.97 / 1.14 |
| Turf, 2 | lidar, cm | 1.3 | 1.6 | 2.3 | 3.6 | 5.8 | 9.5 |
| | pages alone / with noise | 0.30 / 0.80 | 0.24 / 0.66 | 0.46 / 0.56 | 0.90 / 0.89 | 1.06 | 1.24 |

"Pages alone" is a median and "with noise" a geometric mean, so they can cross by a few percent. Few rock,
part-rock and turf windows lie where both the 0.5 m lidar and the level 23 pages exist: read those rows as two places, not a class.

- **Lidar floor.** On flat ground the 1 to 2 m octave holds about 1.0 cm of the instrument's own noise
  ([research 05](../05-wasatch-roughness-spectrum.md)). Turf below 2 m is therefore an upper limit.
- **Two surveys.** Pages come from 1 m products of 2020 and 2023, the reference from 2013. Differences of 10 to 20% above
  4 m are between the surveys.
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
