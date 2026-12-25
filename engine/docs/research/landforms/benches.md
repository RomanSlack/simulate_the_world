# Lake Bonneville shore lines from 64 m down (lane form-benches, 2026-12-25)

Code: `layers/terrain/src/landforms/benches.rs` (`raw`, `weight`, `relief`, `rebound`, `lake_height`). Hash stream 16 x 256.
**M** measured here, **P** published and opened, **D** derived, **E** estimate.

## What it adds
The wide Bonneville and Provo benches are in the survey (`rocks/bonneville.md`). What 32 m means lose are the lines on them and between them: worn risers, level treads, low beach ridges, 16 to 64 m wide on the ground. Nothing here is sharp, because nothing in the lidar is.

## Where a line lies
- **Datum.** The lidar is NAVD88 (P, USGS DEM reports). Pages are WGS84 ellipsoidal. `Site::elev` must be NAVD88: ellipsoidal + 17.1 m at Olympus, + 17.9 m at the lake (from `rocks/bonneville.md`). Fed ellipsoidal heights, every line sits 17 m too high on the hill.
- **Rebound.** Contours of Bills, Wambeam and Currey (Geodynamics of Lake Bonneville), served on ArcGIS as ["Bills Rebound"](https://services.arcgis.com/ZzrwjTRez6FJiOq4/arcgis/rest/services/Bills_Rebound/FeatureServer/0) (P): 0 to 60 m. A polynomial of degree 5 in the cube-face address fits them to 1.1 m rms, 3.3 m at worst (D). At Olympus it gives 30 m; 1552 + 30 = 1582 m is the median back edge that rock-bonneville measured in 108 lidar profiles.
- **Levels before rebound** and their share of it: Bonneville 1552 m, 1.0; Provo 1445 m, 0.8; Stansbury 1356 m, 0.4; Gilbert 1294 m, 0.1. The 1552 is P (rim at Red Rock Pass); the rest is E, set so that the levels fall inside the ranges mapped in the Sugar House quadrangle.
- **Lines keep their height (M).** Profiles by height in windows 0.2 to 1 km apart agree best at the same height, r = 0.3 to 0.5, and disagree at 5 to 6 m. So a line is a number in lake height, the same all around the basin. Between squares 5 to 36 km apart it is **not shown**: after the rebound correction three of five pairs agree a little (r = 0.28 to 0.54, 1 to 1.5 m off), two do not, and chance alone gives 0.12 to 0.30 (sd over shifts).

## What the lidar shows (M, 0.5 m lidar, windows of 128 m)
32 m block means, interpolated with cubics, are subtracted first. "Line relief" is the rms of the part that depends on height only, less the same sum along slanting lines.

| 1 km square (E, N) | split | slope | line relief, m | windows with lines |
|---|---|---|---|---|
| 419, 4473 (spit and hill) | fit | 0.08 to 0.12 / 0.12 to 0.18 | 0.035 / 0.177 | 34 of 169 |
| 427, 4437 (fan) | fit | 0.12 to 0.18 / 0.18 to 0.3 | 0.028 / 0.039 | 17 of 169 |
| 427, 4438 (fan) | fit | 0.08 to 0.18 | 0 | 4 of 169 |
| 427, 4530 (foothill) | fit | 0.18 to 0.3 | 0.119 | 6 of 169 |
| 422, 4462 | test | 0.04 to 0.08 / 0.08 to 0.12 | 0.031 / 0.073 | 68 of 150 |
| 421, 4463 (young fan) | test | 0.04 to 0.08 / 0.08 to 0.12 | 0 / 0.024 | 7 of 152 |
| 431, 4438 | test | 0.08 to 0.12 / 0.12 to 0.18 / 0.18 to 0.3 | 0.013 / 0.084 / 0.098 | 30 of 169 |

- Lines are few and strong, not many and faint: younger fans buried whole stretches.
- Relief grows with slope up to about 0.15, and there is hardly any under 0.06.
- Under 16 m wavelength the lines hold 1 to 2 cm. That is what creep predicts: kappa = 1.1 m2 per thousand years on Bonneville shore scarps ([Hanks and others 1984](https://www.usgs.gov/publications/modification-wave-cut-and-faulting-controlled-landforms), P), over 14 to 18 thousand years, gives a spread of 5.5 to 6.3 m (D). The lines here are 8 to 12 m, so they were 6 to 10 m wide when cut (D). [Andrews and Bucknam 1987](https://www.usgs.gov/publications/fitting-degradation-shoreline-scarps-a-nonlinear-diffusion-model) find faster wear on steep scarps (abstract, from a search result); the drop above a slope of 0.17 in the code is E.

## Result against held-out lidar
Margin set beforehand: line relief within a factor of 2, no octave above the lidar's. The generator was laid on the 32 m means of the tile with its true address.

| Test square | slope | lidar | benches.rs | ratio |
|---|---|---|---|---|
| 422, 4462 (as lake beds) | 0.04 to 0.08 / 0.08 to 0.12 | 0.031 / 0.073 | 0.024 / 0.041 | 0.77 / 0.56 |
| 421, 4463 (as alluvium) | 0.04 to 0.08 / 0.08 to 0.12 | 0 / 0.024 | 0.009 / 0.024 | - / 1.0 |
| 431, 4438 (as lake beds) | 0.08 to 0.12 / 0.12 to 0.18 / 0.18 to 0.3 | 0.013 / 0.084 / 0.098 | **0.072** / 0.094 / 0.057 | **5.5** / 1.1 / 0.58 |

- **Miss:** 431, 4438 at slope 0.08 to 0.12 is 5.5 times too strong (0.050 as alluvium, still 3.8).
- The test in the file uses plane hillsides: 0.050, 0.155, 0.177 m against 0.073, 0.084, 0.098, ratio 0.69, 1.85, 1.81. Waves over 64 m are left out there, as they are in the lidar numbers; with them the middle one is 2.02 and would fail.
- **The test squares were looked at three times.** After the first look I changed the measure: it subtracted a mirrored tile, which on a straight shore has the same lines. After the second I made patches rarer, on the evidence of the fit tiles (20 % of windows with lines against 46 % of mine). So they are no longer fully blind.
- Ground kind was chosen by me per tile, from the picture. `Ground` from the map may differ.
- Slopes: median 5.09 against 5.17 degrees, p90 7.8 against 9.8 (422, 4462). The octaves from 1 to 8 m are 0.1 to 0.5 of the lidar's on purpose: that is shrubs, rills and gullies, other lanes own it.

## The cell mean
`raw` leaves a mean of up to a few cm per level-18 cell. The hump of `site::zero_mean` (3.5 times the mean) drew a quilt of 32 m pillows across every line; line relief and octaves looked fine. So each line is given without its own broad part (the same line spread by 9.5 m), and the median cell mean on real tiles is about 0.01 m. The lidar itself lies 0.07 to 0.08 m from the interpolated means.

## Not done
Tombolos, spits and lagoons as shapes; tufa; the notch as a face; gullies that cut the lines (form-gullies; here lines only fade within 0.3 to 1.5 m above a channel, E).

## Tried
| What | Result |
|---|---|
| Lines every 3 m of lake height, 6 to 8 m wide, `zero_mean` | relief half the lidar's, quilt in the picture; dropped |
| Lines every 5 m, 8 to 12 m wide, tread level at strength 1 | kept |
| Taking the broad part off each line instead of the hump | quilt gone, kept |
| Broad part 11 m, lines 9 to 15 m wide | cell mean 0.040 m, over my limit of 0.035; back to 9.5 and 8 to 12 |
| One amplitude per ground kind | lines everywhere at half strength; replaced by patches |
| Lines matched between squares by lake height | hint at best; levels for the faint lines stay invented (hash) |
