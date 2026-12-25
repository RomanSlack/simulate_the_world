# Limestone ground: pavement and sinkholes

Lane `form-karst`, 2026-12-25. Code: `layers/terrain/src/landforms/karst.rs`, hash stream 25 x 256.
**M** measured here, **S** from a source that was opened, **E** estimate.

## What the lidar shows

- **Central Wasatch: no sinkholes found.** M: three windows of 800 m on Deseret and Gardison limestone (geology by Macrostrat, point by point), UTM 12 N 442500 4499400, 443500 4498500, 445500 4496500. Two hold no closed pit of 0.3 m depth and 12 m2; the first holds 12, all along the road and the river. Only 1 to 7% of these windows lies under 10 degrees. South of about 4497 km the 2020 tile has no data, so the largest limestone outcrop, around Alta, was not seen.
- **Bear River Range above Tony Grove (about 130 km north, dolomite) has both.** M, five windows of 1 km, 1 m, from the 3DEP image service. Which survey each pixel comes from was not checked.

| Window (middle, UTM 12 N) | Split | Pits per km2 | Width q10 / 50 / 90, m | Depth over width q50 | Slope at the pit q50 |
|---|---|---|---|---|---|
| 444435 4640112 | fit | 7 | 8 / 28 / 49 | 0.073 | 5 |
| 444925 4639164 | fit | 24 | 5 / 13 / 38 | 0.101 | 9 |
| 444029 4641281 | test | 7 | 9 / 40 / 162 | 0.052 | 6 |
| 457374 4640333, Peter Sinks | test | 7 | 22 / 80 / 308 | 0.040 | 5 |

Split is by the middle; two of these windows cross a 1 km line, so the 128 m windows in the test are split by their own square.

- **Pavement** (M): patches of broken rock beside smooth grass, cut by long furrows. Relief less the 32 m coarse surface, RMS per octave from 2 to 4 m up, on the rockiest gentle windows: 0.23 to 0.28, 0.42 to 0.49, 0.72 to 0.81, 1.2 to 1.5 m. Each octave is about 1.7 times the one below. Half the ground stays under 14 to 19 degrees while the steepest hundredth passes 60: edges carry the relief, not the tops.
- **Strike** (M, weak): in the pavement window 444925 the 2 to 8 m relief runs N 15 to 60 E 1.2 to 1.4 times as often as evenly; the others show little.

## The process

Rain widens joints into clefts (grikes) and leaves blocks (clints); ice plucked some lower than others. S [1], five vegetation-free slopes: grikes take 16 to 35 cm of every metre at 0.2 to 0.83 per metre, so they are 1.2 to 5 m apart, and depth and width can near 1 m. Sinkholes: S [2], on Aggtelek and Slovak karst 5 to 35 per km2, about 90% on ground under 7 to 8 degrees, rare above 12; depth over width 0.13 to 0.14 on the deepest plateaus; areas log-normal.

## The generator

- **Bricks** along two joint sets, spacing 2.4, 5.5, 13 and 30 m, 1.8 times as long. A brick stands up or down by `STAND` x spacing x c|c|, loses part of its own fall, and ends in a rounded edge. Soil fills a hollow until it spills over the lower edge (`SPILL`); without that rule the pavement had 660 closed pits per km2. Noise over the share of rock decides where it is bare.
- **Sinkholes** 8 to 38 m wide, 23 per km2 of ground under 8 degrees, gone above 17, in clusters. They sit near corners of level-18 cells, moved by up to a quarter cell: there the zero-mean bump is zero. In mid-cell it would fill a large part of the pit again.
- Wavelengths fade by band-30-10's `lacks`, so inside the lidar only the smallest bricks remain.
- **Cost** per `raw` (counted, not timed): 8 hashes for sinkholes (12 where one is), and with bare rock 16 for the noise, 1 for the home, about 20 for the bricks (4 to 6 per size); one square root for the slope, 8 to 13 more in `lacks`, which can be constants. Near the edge of a 512 m home cell the bricks cost twice, at its corner four times.

## Not in it

- Sinkholes wider than 38 m, such as Peter Sinks: they do not fit in a level-18 cell and belong to the pages. 10 m elevation data should hold them; 30 m data only in part.
- Vertical shafts. A height field cannot hold them.
- **Runnels** (S [1]): about one per metre of width (0.77 to 1.15), 15 to 21 cm wide, 13 to 46 cm deep, on 8 to 31 degrees; none under 5. Too narrow for pages; for band-1-03 and materials.
- **Stepped grey ledges**: form-ledges has them (limestone attitude 18 degrees toward 350, from Cascade Mountain).
- Rock share of each window (0.6 and 0.35) is judged by eye (E). It moves the octaves by about a third, so the test proves the shape of the spectrum better than its height.
- The joint strike comes from one place, 130 km away. Other limestones get it too (E).

## Tried

(being written)

## Sources

1. Veress and others 2023, *Limitations of Drawdown Doline Development on Mountainous Glaciokarst*, Glacies 1(2). https://www.mdpi.com/2813-8740/1/2/8 (page summary, table 1 and 3; authors from memory)
2. *LiDAR-Based Morphometry of Dolines in Aggtelek Karst (Hungary) and Slovak Karst (Slovakia)*, Remote Sensing 16, 737, 2024. https://www.mdpi.com/2072-4292/16/5/737 (page summary)
3. USGS 3DEP elevation image service. https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer
4. Macrostrat. https://macrostrat.org/api/v2/geologic_units/map
