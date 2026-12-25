# Floodplains and river terraces, 32 m to 2 m

Lane form-rivers, 2026-12-25. Code: `layers/terrain/src/landforms/rivers.rs`. Hash stream 15 x 256.

## Whose river
The live channel, its banks, its point bars down to the water and about 200 wet oxbows are ADR 0114 (`water-rivers::planform`, `wetland::field`). They are not drawn again. This lane adds the dry floodplain around them: older loops of the same river (22 m wide, twice `HALF_WIDTH`), and, with `raw_by_river`, the newest scrolls parallel to the live inner bank and a levee on the outer one. valley-floor and valley-floor-b2 own the steppe plants and the ground colour, not the relief.

## Where it was measured
The lidar on the pods holds no natural river (looked at the hillshades): the Jordan in x42y451 runs through the city, and the five 0.5 m valley tiles are lake flats and ditches. So one more public tile: **Bear River near Woodruff and Randolph, Utah**, USGS 3DEP 1 m, `UT_Northern_QL2_2018`, tile x49y460, about 120 km from the Jordan (estimate), 1,925 m high, channel about 25 m wide, freely meandering through pasture. File: https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/UT_Northern_QL2_2018/TIFF/USGS_one_meter_x49y460_UT_Northern_QL2_2018.tif
Windows were picked on the hillshade: no road, canal, field edge or water (water = flat to 2 mm). Pasture tracks remain in some. Split by the rule of `landform_stats.py`: km square 495/4596 is test, 490/4596 and 495/4597 are fit.
Numbers are of the residual after the bilinear surface through the 32 m block means is taken out.

| Window (E, N, m) | Split | Slope q50 / q90 / q99 (deg) | Octaves 1, 2, 4, 8, 16 m (cm RMS) | Scroll spacing, crest to swale (m) |
|---|---|---|---|---|
| 490685 4596715 64 | fit | 1.7 / 3.7 / 6.9 | 2.8 3.1 3.3 4.2 3.2 | 13.5, 0.06 |
| 490880 4596690 96 | fit | 1.8 / 4.1 / 7.4 | 2.8 3.6 4.4 4.7 6.3 | 6.5, 0.05 |
| 495796 4597215 96 (old loop) | fit | 1.1 / 2.5 / 4.9 | 1.8 2.5 3.7 6.1 6.7 | |
| 495775 4597070 64 | fit | 1.2 / 2.9 / 6.6 | 2.2 2.8 3.5 5.9 5.2 | |
| 495260 4597040 96 | fit | 0.8 / 1.8 / 5.3 | 1.5 2.0 2.6 3.6 4.1 | |
| 495130 4597420 128 | fit | 0.8 / 1.9 / 4.0 | 1.3 2.0 3.1 5.0 7.6 | |
| 495850 4596815 64 | test | 1.8 / 3.9 / 5.9 | 2.5 3.5 4.0 5.0 4.2 | 15, 0.11 |
| 495800 4596600 96 | test | 1.7 / 4.2 / 8.2 | 2.9 4.6 5.5 6.8 7.3 | 13, 0.12 |
| 495446 4596850 64 | test | 1.7 / 3.9 / 7.4 | 2.6 3.9 6.1 5.9 5.1 | 16, 0.15 |
| 495590 4596610 96 | test | 1.5 / 3.4 / 6.2 | 2.1 3.6 6.0 8.2 9.3 | 5, 0.03 |
| 495235 4596625 64 | test | 1.5 / 3.8 / 7.0 | 2.6 4.0 5.2 5.7 4.4 | |
| 495610 4596940 96 | test | 1.5 / 3.2 / 6.5 | 2.2 3.2 4.9 7.7 8.4 | 10, 0.05 |
| 495120 4596900 96 | test | 0.7 / 1.9 / 7.4 | 1.7 2.2 2.8 3.3 3.6 | 13, 0.07 |
| 490560 4597560 128 (level field, noise floor) | fit | 0.8 / 1.4 / 2.2 | 1.3 1.0 0.8 0.8 0.8 | |

Old scarps on the plain (fit, 62 profiles fitted with an error function): 0.25 to 0.5 m high, kappa t 0.4 / 1.2 / 1.6 m2 (quartiles); 0.5 to 0.9 m high, 0.9 / 2.2 / 5.2 m2. At 1.1 m2 per thousand years that is about 0.4 to 5 thousand years (derived). The same measurement in the test square did not finish.

## Laws and where they come from
| Law | Value used | Source |
|---|---|---|
| Scroll spacing is on average 50% of the channel width | 28 to 52% of 22 m on the flanks, wider at the apex; 10 to 16 m measured in most test windows | Strick, Ashworth, Awcock and Lewin 2018, Geomorphology 310, abstract read ([doi](https://doi.org/10.1016/j.geomorph.2018.03.005)); measured |
| Bend radius over width, mode 2 to 3 | 1.6 to 4.6, most 2 to 3 | Williams 1986, abstract read ([USGS](https://www.usgs.gov/publications/river-meanders-and-channel-size)) |
| Bend wavelength 10 to 14 widths | already in ADR 0114's planform | not repeated here |
| Scarps smooth as by diffusion, 1.1 m2 per thousand years for the Bonneville shore scarps | riser angle = H / (2 sqrt(pi kappa t)); scrolls fade by exp(-kappa t k^2) | Hanks, Bucknam, Lajoie and Wallace 1984, abstract read ([USGS](https://www.usgs.gov/publications/modification-wave-cut-and-faulting-controlled-landforms)) |
| Height of a terrace step 1.5 m, age against height above the river | estimate | taller risers are in the survey; no terrace flight of the Jordan was measured |
| Depth of a filled channel 0.3 to 0.8 m when young, levee 35% of it | estimate, checked only through the octaves | |

## Tried
