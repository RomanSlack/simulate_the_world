# Alluvial and debris fans at the mouths of the Wasatch canyons

Lane `rock-alluvial-fan`, 2026-12-25. Form: `layers/geology/src/forms/alluvial_fan.rs`.
**M** measured or reported by the source, **D** derived here (how is stated), **E** estimate.
Whole-fan shape belongs to `scout-talusfans`, lake gravel to `rock-bonneville`.

## Slope against basin area (D, this lane)

Own measurement: USGS 3DEP 1/3 arc second averaged to 2 arc seconds, steepest-descent drainage on the depression-filled surface, 55 mouths on the front between 40.50 and 40.95 N. A mouth is the last point where the lower valley side stands 30 m above the channel 240 m out. Slope is the fall along the flow path. A = basin area in km2.

| Distance below the mouth | Slope (percent) | r (log-log) | Scatter |
|---|---|---|---|
| 0 to 300 m | 20.8 A^-0.34 | -0.73 | 0.22 dex |
| 300 to 600 m | **16.1 A^-0.32** | -0.77 | 0.18 dex |
| 600 to 1000 m | 8.6 A^-0.17 | -0.40 | 0.27 dex |

Limits: the path follows the present channel, which is often trenched and in places reaches the Provo bench or a street within 1 km, and some mouths belong to lake deltas, not fans. So the last row is weak.

| Quantity | Value | Mark, source |
|---|---|---|
| Debris-flow deposits start / end, Davis County canyons | 10 % / 4 to 5 %; Facer 17 % / 6 % | M [1] p. 16 |
| Steep upper fans / gentle toes | 6 to 8 deg / 2 to 3 deg | M [2], quoting National Research Council 1996 |
| Deposit slope, eight Utah debris flows of 1983 and 1984 | site means 6 to 13 % | M [3] table 4 |
| Lidar windows on natural fans (below) | 4.8 to 9.2 deg | D |
| Run-out on the fan, Santaquin 2002 | 366 to 914 m | M [4] table 1 (1,200 to 3,000 ft) |
| Fan radius against basin area, Wasatch | not found | the code's 0.69 A^0.45 km is E: ask `scout-talusfans` |

## Levees and old channels (D, this lane)

UGRC 2013 lidar, 0.5 m bare earth, seven windows of natural fan surface (Payson to Santaquin foot of the Wasatch, UTM 12N km 427/4437, 427/4438, 431/4438; Lake Mountains side 421/4463). Transects across the slope every 10 m, height minus a 20 m sigma mean, ridges and troughs with a prominence of at least 0.12 m.

| Quantity | Six windows, 5.9 to 9.2 deg: 10 / 50 / 90 % | Gentle window, 4.8 deg |
|---|---|---|
| Ridge height (m) | 0.14 to 0.20 / **0.29 to 0.63** / 1.16 to 1.96 | 0.14 / 0.28 / 0.55 |
| Ridge width at half height (m) | 3.5 to 8 / **10 to 19** / 38 to 85 | 4 / 14 / 45 |
| Channel depth (m) | 0.14 to 0.20 / **0.32 to 0.64** / 1.1 to 2.2 | 0.14 / 0.29 / 0.57 |
| Channel width at half depth (m) | 3 to 6 / **7 to 12.5** / 19 to 27 | 3 / 6.4 / 20 |
| Ridge to ridge across the slope (m) | **33 to 38** | 35 |
| Relief, standard deviation (m) | 0.32 to 0.56 | 0.17 |

The channels run straight down the fan and fork: seen from the air the fan is a sheaf of long stripes, not spots. These are old, softened forms. Fresh ones are narrower and steeper:

| Quantity | Value | Mark, source |
|---|---|---|
| Fresh paired levees, Santaquin 2002 | up to 0.9 m high, "sharp lateral margins and steep flanks" | M [4] |
| Fresh lobes farther down | generally under 0.6 m thick, softer edges | M [4] |
| Fresh deposits, central Utah | generally under 0.5 m, at most 4.0 m; levees thicker than the flow | M [3] |
| Width of a fresh levee | not found; 2.5 m in code | E |
| Share of the fan that is active | 0.29 A^-0.167, 52 fans in Owens Valley (desert) | M [5]; the code takes a third of it for the greener Wasatch (E) |

## Boulders

| Quantity | Value | Mark, source |
|---|---|---|
| Largest boulders along one debris flow, Lower Gooseberry I | over 2.0 m at 95 m, 1.5 m to 115 m, 1.0 m to 245 m, 0.5 m to 380 m, 0.2 m to 610 m, deposit 765 m long | read by eye from the map, +-20 m, [3] fig. 4 |
| Same as a law | **3.1 m x exp(-3.6 t)**, t = distance / length: 2.0, 0.98, 0.52, 0.18 m at t = 0.12, 0.32, 0.50, 0.80 | D |
| Where they lie | the largest in the middle and near the mouth; gathered in levees and at fronts | M [3] |
| Largest clasts, upper part, Santaquin (limestone and quartzite range) | about 0.9 m | M [4] |
| Largest known, Willard Canyon 1923 | 50 tons, 400 m below the mouth | M [1]; 3.2 m across as a sphere of 2,650 kg/m3 (D) |
| Boulders standing 0.3 m or more above old fan ground | 0.1 to 2.9 per hectare, so 60 to 300 m apart | D, same lidar; a lower bound, since bare-earth filters remove stones, and some may be shrubs |
| Oldest fans (Qaf5, south of Olympus Cove) | "boulders common on weathered surfaces" | M [6] |
| Number against size, N(>D) as D^-2.5 | not found for these fans | E |

## Stones, roundness, matrix

| Quantity | Value | Mark, source |
|---|---|---|
| Upper fan | pebble to cobble gravel, boulders near bedrock, in sand, silt and clay; poorly sorted | M [6] Qaf1, Qaf2, Qaf4 |
| Toe | sand, silt and clay on gentle distal slopes | M [7] Qafy |
| Fresh flow, mouth to toe | clayey gravel to clayey sand, matrix-supported; a clean gravel and cobble lag stays in the channel | M [4] |
| Matrix finer than 2 mm | silt and clay 38 to 79 %, clay 14 to 37 % | M [3] table 5 |
| Rock fragments below the topsoil | 35 to 60 % by volume | M [8] Kilburn |
| Rock fragments in the topsoil | 15 to 35 % (Kilburn), 15 % (Harkers) | M [8] |
| Stone cover, fresh ground | 0.60 at the head, 0.16 at the toe | D at the head (area share = volume share); toe E |
| Stone cover, grown-over ground | 0.32 at the head, 0.05 at the toe | same |
| Clast shape, small steep basins | coarse angular clasts | M [3] |
| Clast shape, Neffs, Spring, Emigration, Mill Creek | subangular to well rounded | M [6] |
| Roundness 0 to 1 (talus 0.1, lake gravel 0.75) | 0.27 + 0.20 log10 A | E, fitted to the two rows above: 0.33 at Tolcats, 0.46 at Neffs, 0.69 at Big Cottonwood |

Colour of the fine earth, linear Rec.709, Munsell renotation as in `tools/osd_colours.py`:

| Ground | Dry | Wet | Mark |
|---|---|---|---|
| Fresh matrix: Kilburn C 2.5Y 5/4 and Borvant 10YR 5/3, wet 2.5Y 4/3 and 10YR 3/3 | 0.268 / 0.182 / 0.086 | 0.130 / 0.084 / 0.037 | M colours [8], mean D |
| Holocene surface, 10YR 4/2, wet 3/2 | 0.156 / 0.110 / 0.070 | 0.089 / 0.059 / 0.036 | M [8] Bingham, Cleverly |
| Pleistocene surface, 10YR 3/2, wet 2/2 | 0.089 / 0.059 / 0.036 | 0.045 / 0.028 / 0.015 | M [8] Harkers, Kilburn |
| Cut into an old fan (clay subsoil), 7.5YR 5/4, wet 4/3 | 0.305 / 0.170 / 0.088 | 0.183 / 0.103 / 0.058 | M [8] Harkers Bt1; not in the form |

Fresh ground is 1.7 times paler than the Holocene surface and 3 times paler than the Pleistocene one. The dark topsoil is the rule; pale stripes mark only recent flows.

**Plants.** Kilburn: bluebunch wheatgrass, sand dropseed, Indian ricegrass, needle-and-thread, big sagebrush, oakbrush. Harkers: oakbrush, sagebrush, mulesear, cheatgrass (M [8]). Cover 0.05 fresh, 0.65 Holocene, 0.75 Pleistocene, and litter: E.

## Source rock by canyon

Share of the bedrock in the basin, percent (D: USGS state geologic map 1:500,000, classes of `build_rock.py`, over the basins above; till and alluvium left out). Names are placed by latitude.

| Canyon | km2 | Quartzite, sandstone | Carbonate | Shale, argillite | Granitic | Metamorphic |
|---|---|---|---|---|---|---|
| Farmington to Centerville (40.90 to 40.94) | 2 to 8 | 0 | 0 | 0 | 0 | 100 |
| Dry Creek (40.777) | 6.5 | 26 | 54 | 20 | 0 | 0 |
| Emigration (40.750) | 47 | 24 | 49 | 27 | 0 | 0 |
| Mill Creek (40.689) | 56 | 24 | 36 | 40 | 0 | 0 |
| Neffs (40.676) | 9.0 | 57 | 43 | 0 | 0 | 0 |
| Tolcats, Heughs (40.649, 40.638) | 2.1, 4.7 | 100 | 0 | 0 | 0 | 0 |
| Big Cottonwood (40.620) | 133 | 55 | 23 | 14 | 8 | 0 |
| Little Cottonwood (40.575) | 69 | 23 | 10 | 0 | 67 | 0 |
| Bells and south to Corner (40.564 to 40.513) | 1 to 10 | 4 | 0 | 0 | 96 | 0 |

The state map puts Cambrian and Precambrian quartzite with its argillite in one class, so argillite is too low at Big Cottonwood. Stone colours are those of `measured-optics.md`; no gneiss spectrum is there, grey granite stands in (E).

## What the engine draws today

- `swarm/soil` takes stone cover and roundness per soil map unit: flat within a unit, 0.65 for all alluvium. No change from head to toe, no channels, no size sorting.
- `terrain-micro/talus.rs` puts blocks below walls only: no boulders on fans.
- Inside the 1 m lidar the old levees are already in the ground. **Do not add `relief_m` there.** Feed the height above a 20 m mean to `zones_from_relief` so that stones follow the real channels.

## Wiring

Everything is in `forms/alluvial_fan.rs`, `std` only. Nothing is wired and nothing was rendered in the engine.

1. `layers/geology/src/lib.rs`: `pub mod forms { pub mod alluvial_fan; }`, joined with the other rock forms.
2. One `Fan` per canyon mouth: `seed` from the integer address of the head, `basin_ha`, `rocks` (constants per canyon), `radius_m` and `arc_deg` from `scout-talusfans` if it has them, else `radius_m(km2)` and 120. The list of 55 mouths is not in the repo; the table of canyons above has the large ones.
3. Material: `fan.at(down, across, lidar)` in metres from the head. In the soil lane's `SoilParams`: `dry` = `fines[0]`, `tex.z` = `stone_cover`, `tex.w` = `roundness`, `lith.w` = `litter`. Stone colour: `ROCKS` weighted by `rocks`.
4. **On lidar terrain pass `Some(height above the 20 m sigma mean)`** and add no relief. Then old channels come from the ground itself and only the fresh flows are generated. `mean` does not cover this case.
5. Without lidar pass `None` and add `relief_m`.
6. Far view: `fan.mean(r).bare` (dry, wet). Equal to the near mean within 3 % (tested without lidar).
7. Boulders: for `ring` in -1 (fresh flows) and 0 up, `lane` in 0..`fan.lanes(ring)`: `track`, `levee_boulders`, `levee_boulder`; and `field_boulder(cell)` on 16 m cells. The caller drops those outside the arc. They want the block meshes of `terrain-micro/talus.rs`, rounded by `roundness`, sunk by `buried`.

What the form gives against the lidar (60 fans of 3 km2, same transect method, old channels only):

| | Lidar | Form |
|---|---|---|
| Ridge height / width, upper fan (m) | 0.29 to 0.63 / 10 to 19 | 0.55 / 11.5 |
| Channel depth / width (m) | 0.32 to 0.64 / 7 to 12.5 | 0.55 / 10.5 |
| Ridge spacing (m) | 33 to 38 | 34.5 |
| Standard deviation, upper / gentle ground (m) | 0.32 to 0.56 / 0.17 | 0.33 / 0.12 |
| Ridge height, gentle ground (m) | 0.28 | 0.31 |
| Boulders over 0.3 m proud, per hectare | 0.1 to 2.9 | 1.9 |

The form was tuned to these numbers, so the match shows that it can carry them, not that it predicts other fans.

## Sources

1. Wieczorek et al. 1983, [USGS Open-File Report 83-635](https://pubs.usgs.gov/of/1983/0635/report.pdf).
2. Giraud 2005, [UGS Miscellaneous Publication 05-6](https://ugspub.nr.utah.gov/publications/misc_pubs/MP-05-6.pdf).
3. Lips 1993, [UGS Contract Report 93-3](https://ugspub.nr.utah.gov/publications/contract_reports/CR-93-3.pdf).
4. McDonald and Giraud 2002, [Santaquin debris flows](https://ugspub.nr.utah.gov/publications/non_lib_pubs/techrpt/santaquin0902.pdf).
5. Mihir et al. 2015, [EGU2015-12233](https://opac.geologie.ac.at/ais312/dokumente/EGU/EGU2015-12233.pdf).
6. McKean 2020, Sugar House quadrangle, [UGS M-285DM](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.pdf).
7. [UGS M-283DM](https://ugspub.nr.utah.gov/publications/maps/m-283/m-283.pdf), the quadrangle west of it.
8. NRCS series [Kilburn](https://soilseries.sc.egov.usda.gov/OSD_Docs/K/KILBURN.html), [Harkers](https://soilseries.sc.egov.usda.gov/OSD_Docs/H/HARKERS.html), [Cleverly](https://soilseries.sc.egov.usda.gov/OSD_Docs/C/CLEVERLY.html), [Bingham](https://soilseries.sc.egov.usda.gov/OSD_Docs/B/BINGHAM.html), [Borvant](https://soilseries.sc.egov.usda.gov/OSD_Docs/B/BORVANT.html).

Looked for and not opened (paywall or refused): Blair and McPherson 1998 (Dolomite fan), de Haas et al. 2019 (Saline Valley lobes). No value here is from them.
