# Playa and mudflat

Generator: `layers/terrain/src/landforms/playa.rs` (lane form-playa, hash stream 19 x 256). `raw` for height pages (32 m to 2 m), `fine` for 2.3 m salt polygons and 0.6 m mud plates, which pages of 1.1 m average away.

## What real ground this follows
No lidar of the Great Salt Lake flats is on the pods. The 0.5 m UGRC 2013 lidar has a natural lake flat beside Utah Lake, four 1 km tiles at 1,369 to 1,371 m: fresh to slightly salt mud, not a salt playa. It is the nearest measured ground of this kind here. Tile 424_4430 is the **test** tile (km sum divisible by 3); 422_4434, 425_4430 and 425_4431 are fit.

Measured (ran), 64 m windows, slope under 1 %, minus the bilinear surface of their 32 m means. RMS in mm:

| wavelength | noise | fit median (3 tiles) | test median | test q90 | generator median | generator q90 |
|---|---|---|---|---|---|---|
| 1 to 2 m | 10.7 | 10.9 to 11.3 | 11.4 | 13.4 | 1.9 | 6.9 |
| 2 to 4 m | 8.6 | 8.9 to 9.7 | 10.1 | 15.1 | 3.7 | 10.2 |
| 4 to 8 m | 6.3 | 6.2 to 7.4 | 8.7 | 17.5 | 5.1 | 15.2 |
| 8 to 16 m | 4.2 | 4.3 to 5.8 | 7.8 | 20.6 | 7.1 | 14.4 |
| 16 to 32 m | 2.5 | 4.1 to 4.7 | 8.1 | 23.8 | 7.0 | 18.2 |

"Noise" is the quietest tenth of the windows of fit tile 425_4430. It is an estimate of the instrument (real mud is in it too), and all of the lidar's signal below 2 m is of that size. So the lidar is only an **upper limit** there. The generator has no noise and is compared with the lidar less that noise.

Share of ground more than 6 cm below its 32 m surface: fit 0.8 to 2.2 %, test 3.2 %, generator 1.7 %. More than 6 cm above: fit 1.6 to 2.4 %, test 4.1 %, generator 1.4 %.

Forms on the hillshade: single trunks with short bushy branches (depth 0.13 m median, 0.74 m at the deepest tenth of the largest; half width 0.5 to 4 m), double low ridges along old shore lines (run right across a 1 km tile, about 0.1 m high, 25 to 40 m wide by eye), patches of low mounds (median 3 m across and 0.04 to 0.05 m high at a 2.5 cm threshold, up to 40 to 100 per ha in patches; part of the smallest is noise).

## Published numbers
| what | number | source | status |
|---|---|---|---|
| RMS height at 1 cm sampling, plots of 30 m | Lordsburg Playa 0.55 to 1.3 mm, Willcox Playa 4.8 to 6.6 mm, Soda Lake 11 to 14 mm, Death Valley salt 26 to 36 mm | Pelletier and Field 2016, Earth Surf. Dynam. 4, 391, table 1 | read |
| largest elements at Willcox | 1 to 3 m | same | read |
| salt polygons, Owens Lake | about 2 m across, ridge zone about 0.4 m either side | Lasser et al., arXiv 1902.03600 | read |
| salt ridges, Sua Pan | spacing 0.1 to 0.6 m, height 8 to 14 mm, growth up to 30 mm in a week | Nield et al. 2015, Geology 43, 31 | read |
| giant fissures, Black Rock Desert | 100 to several hundred feet apart | Willden and Mabey 1961 (USGS abstract) | read, abstract |
| fissures, Rogers Playa | up to 1 m wide, 5 m deep | Neal (ed.) 1968, AD0669094 | search excerpt only, the file could not be opened |

## Generator
- **Swell:** four octaves of value noise. **Streaks:** one 8 m noise drawn out along the wind (direction from the south-south-west: estimate).
- **Old shore lines:** at most one per 0.4 m of height, chosen by hash of the height step, so the same line lies at the same height everywhere. They fade out above a slope of 0.4 to 0.6 %.
- **Channels:** trunk points on level 16, branch points on level 20, each joined to a neighbour nearer to the trunk (idea: Gaillard et al. 2019, "Dendry"). Who joins whom is integer arithmetic. Depth grows toward the trunk, and with drainage area from 0.18 to 0.50 m.
- **Giant fissures** (only `Ground::Playa`): level-17 polygons (64 to 75 m), trough 3 m wide and 0.1 m deep. Width and depth are estimates: healed fissures seen at 1 m sampling. None is visible on the Utah Lake flat.
- **Mounds** under plants in patches, on ground raised by up to 4 cm.
- **`fine`:** salt ridges 45 mm high (estimate, above Sua Pan's 14 mm, below the search excerpts' 0.4 m) and mud cracks 20 mm deep at 1.2 to 3.2 cm half width (estimate). Mean zero to 1 mm.

`weight` = kind of ground (playa 1, lake beds 0.7, alluvium 0.25: estimates) times flatness, 1 up to a slope of 0.6 % and 0 from 2 %.

## Limits
- **Channels do not know the fall.** Trunks run by hash, not by the 30 m surface, whose noise on such flats is larger than the fall itself. On ground steeper than about 0.3 % a channel can cross the slope.
- **Old shore lines follow the height field they are given.** On 30 m radar data with decimetre noise they would trace that noise; the slope limit hides most of it. Not yet seen in the engine.
- Two tiles contain man-made lines (tracks, a triangular bank); they were not cut out, so the test q90 is a little high.
- Relief this low is seen mostly through tone. Moist and dry mud, salt and streaks need colour (soil, bind-moisture); this file gives none.

## Who draws which polygon
form-playa: 64 to 75 m in pages, 2.3 m and 0.6 m in `fine` (nothing draws `fine` yet). soil: 12.5 cm and 3 cm in `soil_gen.slang`. bind-cracks draws none on playa. The step of 0.2 to 0.4 m is open.

## Tried
- Trunks on level 17, every branch straight to the nearest trunk: parallel combs, 5.0 % of ground below 6 cm, octaves 8 to 32 m 30 to 54 % over the lidar's limit. Dropped for level 16 trunks and a shared favourite neighbour.
- Polygon points in the middle half of their cells: borders follow the grid like bricks. Rows now set off by half a cell, wider jitter, bent.
- A seam test at cell borders only did not catch a channel net that changed inside cells; replaced by a scan of 24 km of lines, which does (7.5 mm against 4.2 mm, limit 5 mm).
