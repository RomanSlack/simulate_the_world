# Dunes, coppice mounds and ripples (form-dunes, stream 20)

Code: `layers/terrain/src/landforms/dunes.rs` (`raw`, `raw_held`, `weight`, `relief`, `ripples`, `wind`, `lat_lon`).
Marks: **ran** (measured or computed here), **read** (in a source I opened), **estimate**.

## What the lidar shows
- The lidar of this repo has no dunes (hillshades of the five valley-floor tiles, and of x42y451, which is city; the mountain tiles were not looked at). One spit near Utah Lake carries a few low mounds.
- So I fetched public USGS 3DEP 1 m tiles of real Utah dunes to pod 5, `/root/l6/form-dunes/lidar/`: Knolls (`x30y451`, `x31y451`, project UT_WestEast_B22) and Little Sahara (`x38y440`, UT_StatewideCenSouth_2020_A20). URL: `https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/<project>/TIFF/USGS_1M_12_<tile>_<project>.tif`. The pod is temporary: fetch them again to repeat this.
- Four kinds, by how much sand lies there. All numbers from 256 m windows, relief after taking out the 32 m means (ran):

| kind (`supply`) | window | relief at 1 / 2 / 4 / 8 m blocks, m | slope 50 / 75 / 90 / 99%, deg |
|---|---|---|---|
| playa with few mounds (0.15) | E312700 N4503400 | .013 .020 .026 .033 | 0.6 1.2 2.3 5.2 |
| coppice mounds (0.40) | E311600 N4504850 | .038 .070 .121 .183 | 3.1 5.1 7.2 11.3 |
| mounds grown into vegetated dunes (0.70) | E310850 N4502850 | .102 .184 .306 .438 | 8.5 12.8 18.0 28.0 |
| bare moving dunes (1.00) | E381594 N4395206 | .112 .218 .404 .705 | 10.7 17.5 23.8 29.7 |

- Coppice field E309274 N4508700: 56 mounds per ha, nearest neighbour 8 m (5 to 13), height 0.49 m (0.26 to 0.91) (ran; peaks over a 25 m background, so merged mounds count once).
- Slip faces of the bare dunes: the share of ground per 2 degrees falls slowly from 20 to 30, then sharply: the limit is 32 to 34 degrees (ran, 1 m grid). Two sets of ridges cross and make bowls.

## Process and law
- Sand goes where wind over 6 m/s takes it: drift = sum of U^2 (U - 6) (Fryberger and Dean 1979, as given by Jewell and Nicoll 2011, read).
- Height against spacing: closely packed dunes are as high as their two faces allow, H = L up down / (up + down) = 0.11 L with 8 degrees windward and 29 slip face (derived; both faces fitted). **Lancaster 1988 was not opened**: web searches did not show its equation and I did not get the paper itself. The generator does not use it.
- These 24 to 34 m waves stand for the crests of the real 100 m dunes, whose broad shape is in the coarse page. They are not a field of small dunes.
- Mounds: Inner Mongolia nebkhas are 0.6 to 12 m long and 0.03 to 1.1 m high (koreascience JAKO200910103481883, read), as at Knolls.
- Ripples: spacing grows with wind, height about 4% of it in the field (Andreotti, Claudin and Pouliquen 2006, arXiv cond-mat/0506758, read). Ours: spacing 0.117 m at the test place, height / spacing 0.049 (ran), range 7 to 20 cm from the brief.
- Crests are phasor noise (Tricard et al. 2019, from memory, not opened).

## Wind
Table `DRIFT`: ERA5 hourly 10 m wind 2016 to 2020, whole year, 16 points, from the Open-Meteo archive (the source of `layers/water-lakes/tools/wind_clim.py`; the repo itself holds June only). Sand goes toward (ran):

| place | ERA5 table | check |
|---|---|---|
| Little Sahara | 35 deg, constancy 0.73 at the nearest point | Milford station 27 deg, 0.69 (Jewell and Nicoll); slip faces in the lidar face 73 to 79 |
| Knolls | 89 deg | slip faces 59 to 73; "predominantly from the southwest" (Dean 1978, in Jewell and Nicoll) |
| south shore of the Great Salt Lake | 145 deg | **Salt Lake City airport station says 4 deg** (Jewell and Nicoll) |

So the direction is right to about 20 to 40 degrees in the west and unproven at the lake shore. Outside 39.5 to 41.75 N, 114 to 111.75 W the nearest edge value holds: a guess.

## Result against the lidar
Margin, set before the first run: 25% (99% slope: 35%), because two lidar windows of one kind differ by that much. Four test windows (in view while tuning): all 32 numbers inside. Five blind windows: 4 of 40 missed at first sight (28 to 40%); after four trims made knowing that, 1 misses: median slope 3.3 for 2.5 degrees at E311750 N4504600, a field with bare flats. It is written into the test as a known miss.
Shared contract (bind-seams): PASS. Tests seen failing: like_the_test_windows, mean_table_holds and ripples_are_ripples while building, wind_is_the_climate and only_where_sand_can_lie on a broken copy. The test copied from `site.rs` was not broken here.

Misses:
- Bare dunes: the steepest 1% starts at 32 to 35 degrees, in the lidar at 29 to 31: 2 to 5 degrees too steep where two shapes add. The drawn slip face is 29, not the 32 to 34 asked for; with 31 every number of the bare dunes was worse.
- Crests join less than in the lidar, some end in thin blades.
- `supply` (sand 0.65, lake beds 0.22, playa 0.08, patches of 600 and 150 m) and `weight` are estimates. The kinds are measured, where each one lies is not.

## Tried
1. One bent wedge per cell, highest shows: right numbers, looked like fish scales. Dropped.
2. No expected mean taken out: the correction bump drew the 32 m cells as a chessboard, up to 2 times too rough. `MEAN` fixes it; the test prints the table to paste after any change of a shape.
3. Two crossed phasor trains with true metre distances from the brink: kept.
4. Mounds up to 0.42 cells off centre: rows showed. 0.67 cells and patches of sand: kept.
