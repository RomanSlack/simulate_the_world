# Wet valley floors and beaver ponds

2026-12-25, form-springs (hash stream 31). Code: `layers/terrain/src/landforms/springs.rs`.

## What the lidar shows

Method: 64 m windows of valley floor, at 1 m: mean slope under 0.11, low against the lowest ground within 120 m,
no roads, pads or flat triangles (by smoothness). The coarse surface is a Catmull-Rom surface through 32 m
means, taken from the lidar and from the generator in the same way. Medians, RMS height per octave (block
means of side b less those of 2b), m. `fit` and `test` by km square, as in `tools/landform_stats.py`.

| Ground | Slope | Windows | b = 1 | 2 | 4 | 8 | 16 m | Slope p25 / 50 / 75 / 90, degrees |
|---|---|---|---|---|---|---|---|---|
| High Wasatch floors, fit | 0.03 to 0.06 | 21 | .074 | .123 | .200 | .278 | .292 | 3.2 / 5.6 / 9.0 / 12.9 |
| High Wasatch floors, test | 0.03 to 0.06 | 19 | .074 | .126 | .181 | .241 | .315 | 3.0 / 5.2 / 8.8 / 13.5 |
| High Wasatch floors, fit | 0.06 to 0.11 | 24 | .078 | .130 | .227 | .328 | .397 | 3.8 / 6.5 / 10.4 / 15.6 |
| Old lake bed by Utah Lake, fit | under 0.004 | 414 | .010 | .007 | .005 | .005 | .005 | 0.4 / 0.6 / 0.8 / 1.1 |
| Old lake bed by Utah Lake, test | under 0.004 | 155 | .010 | .009 | .008 | .009 | .010 | 0.4 / 0.6 / 0.9 / 1.2 |
| Valley floors by Utah Lake, test | 0.012 to 0.03 | 109 | .016 | .022 | .031 | .042 | .055 | 1.3 / 1.8 / 2.3 / 3.1 |

Mountain windows: USGS 3DEP 1 m (2020), UTM 12 N 441 to 450 km E, 4498 to 4500 km N, 2100 to 2600 m, mostly
the floor of Big Cottonwood Canyon. The clearest wet ground is at 445,370 E 4,499,814 N (test) and 446,394 E
4,499,110 N (fit). Old lake bed: UGRC 0.5 m (2013), 420 to 426 km E, 4430 to 4447 km N.

- **Form.** Small sunken channels, 2 to 5 m wide, wind, fork and close round islands. Broken lumpy ground lies
  along them, smooth lawns lie between. More hollows than bumps: skewness -0.2 to -0.7.
- **No steps across the slope.** Slope along the fall over slope across it is 0.8 to 1.1 on these floors.
  Terracettes of a fen, if there, are under the 1 m cell. So the generator has none.
- **Lake beds are ten to thirty times smoother.** At 1 m the lidar's own noise (about 0.01 m) hides them.
- **No beaver pond found.** A search for level patches with a drop below them found none in the two high tiles.
  In the Salt Lake City tile it found yards and house pads. Pond shapes below are from papers.
- **Not checked:** that every mountain window is wet. Lidar shows form, not water. Some windows hold a creek bed
  or the edge of a moraine, which is why their 16 m octave is large.

## Beaver ponds: published measurements

- Karran et al. 2017, [preprint hess-2016-352](https://hess.copernicus.org/preprints/hess-2016-352/hess-2016-352.pdf), table 2:
  40 surveyed ponds. The 21 at Logan, Utah (14 to 34): depth 0.25 to 1.65 m, median 0.60; dam length 3 to 87 m,
  median 13; area 15 to 1,123 m2. Volume = A h / (1 + 2/p), p median 0.91 (0.45 to 2.58).
- Hafen et al. 2020, [doi 10.1002/esp.4921](https://doi.org/10.1002/esp.4921): 500 dams in Utah and Idaho. Secondary
  dams (85%) are 0.87 m high (sd 0.31), primary ones 0.46 m more. 82 complexes hold 1 to 21 dams, mean 6.1
  (mean of the fitted lognormal 4.7).

Derived: depth = h e^1.4, with e falling evenly from the dam to the shore of a parabola, has p = 0.91
(mean depth 0.31 h). The generator's ponds have p = 1.0, because the inner face of the dam is a slope.
Estimates: freeboard 0.12 m, crest 2.5 m wide, front 35 degrees, a quarter of the 512 m blocks lived in, gaps of
4 to 20 m, no dams where the creek is steeper than 0.12 to 0.2.

## The generator

- `raw`: large channels are the zero line of a gradient noise (level 18, bent by 19 and 20), small ones of a
  second (19 to 21). The distance to a line is the noise over its gradient. Both fade on quiet floors. The five
  finest noises make swells and lumps; lumps are strong near channels. Large channels lie in a hollow 24 m across. Each part is multiplied by
  `lacks(wave, half)` of band-30-10. Cost, one core of pod 8: 0.8 to 0.95 us; 28 hashes and about 12 roots a call.
- `Dam`: one pond with one water level. Its level is set so that dam and pond hold as much ground as they
  take on the slope they were built for. `ground(site, natural)` clamps the natural ground between the dam and a
  cut bank, so the water is held whatever the ground was. It must come after the cell means are taken out.
- `complex`: the dams of one block of a creek. The caller walks the creek line; `Site` cannot find it.

## Against the test windows

Margin 25%, set beforehand: the middle half of the test windows spans about -30% to +40%.

| | b = 1 | 2 | 4 | 8 | 16 m | p25 | p50 | p75 | p90 |
|---|---|---|---|---|---|---|---|---|---|
| Test windows | .074 | .126 | .181 | .241 | .315 | 3.0 | 5.2 | 8.8 | 13.5 |
| Generator | .076 | .121 | .159 | .203 | .146 | 3.7 | 5.8 | 9.1 | 13.0 |

Lake bed at slope 0.002: generator .004 .006 .008 .010 .007 m, test medians .010 .009 .008 .009 .010, bound in the
test: their upper quartiles .012 .013 .013 .016 .020.

The 16 m octave (waves of 32 to 64 m) misses by 54%. It belongs to the coarse level, whose cell means this
file may not change, so the test leaves it out. The gentlest quarter of the ground is 24% too steep, at the edge of the
margin: the lidar has flatter lawns. **Not a blind test:** the constants were tuned with the test numbers on the
screen (fit and test medians differ by at most 15%). check-forms should draw its own windows.

## Tried

1. Value noise with channels at its zero lines: right octaves, but its grid showed in the hillshade. Dropped.
2. Gradient noise, large channels at level 19: no grid, but channels about every 10 m where the lidar has some 30 to 60 m (by eye). Moved to level 18.
3. Swells n |n|, for more flat ground: isolated blobs, octaves up to 40% too high. Dropped.
4. Pond outline by e over its gradient alone: far from a narrow pond the distance is ten times too small, and
   its cut bank ran up the valley as a trench. The box around the pond now bounds it; a test guards it.
5. Pond shore bent by noise of 2 to 4 m: the dam folded and leaked. Now 8 m noise, at most 1.2 m.

6. Relief of 8 to 32 m from swells: octaves right, but the lawns looked like dunes beside the lidar. Most of it now
   sits in the hollow along each large channel. A hollow with long tails made the lawns 37% too steep, so it ends at 12 m.

## Not yet

Spring heads (the lidar tile 425/4431 shows a branched, sapped one), tussocks under 1 m (band-1-03), old silted
ponds, the colour and plants of wet ground (wetland, bind-moisture).
