# Mutual Formation (Neoproterozoic), Mount Olympus and the Cottonwoods

2026-12-25, lane rock-mutual. Form: `layers/geology/src/forms/mutual.rs`. Neighbours: Tintic Quartzite above, Big
Cottonwood Formation or Mineral Fork tillite below (their own files). **Measured**: a source gives it, or this lane
measured it on map, lidar or air photo. **Derived**: the sum is shown. **Estimate**: judgement.

## How to tell it from the Tintic

1. **By the map, not by the state map.** The engine's field takes its rock from SGMC (1:500,000). On a 40 m grid over the
   UGS 1:24,000 polygons [1], of 1.68 km2 mapped Mutual the state map calls **44 % Tintic** (`CA1;5`), 35 % the
   Precambrian unit (`pCAs;5`, Mutual, Big Cottonwood and Mineral Fork in one) and 21 % loose ground. Splitting our one
   class on the SGMC label would therefore paint the Mutual cliffs as Tintic. Use the polygons, or near the summit
   rock-big-cottonwood's band: +30 to +280 m along the engine's bed normal (52.7 toward 340.1) from the summit ground.
2. **By structure and by single beds, not by one purple tint.** In the 2018 air photo [2] weathered Mutual cliffs are only
   slightly redder than Tintic cliffs: green over red 0.913 against 0.936 (slope over 45 deg, low vegetation index), or
   0.915 against 0.940 (slope over 40 deg, no vegetation index). A uniformly maroon Mutual would be wrong at a distance.
   What differs is the share of dark red pixels: 15 % against 8 % over the whole band, 19 to 21 % between 50 and 150 m
   over the base.
3. **By the talus.** Open talus of the maroon beds at the head of Neffs Canyon (UTM 12N 436200 E, 4501200 N) is plainly
   purple-brown and 0.68 / 0.73 / 0.75 times as bright (R / G / B) as the tan talus next to it (that it comes from the maroon beds is
   inferred from place and colour). It is the clearest maroon I found in the air photo.

## Map symbols and exposure

| question | answer | source |
|---|---|---|
| UGS 1:24,000 | `Zm`, Sugar House quadrangle; Tintic `Ct`, Big Cottonwood `Zbcq` (quartzite) and `Zbcs` (argillite) | [1] |
| UGS canyon guide | `pCm`, "also includes Mineral Fork Tillite in Big Cottonwood Canyon" | [3] |
| SGMC in the engine | `UTpCAs;5`, "Mutual, Inkom, ... Formations", rock type sandstone, conglomerate, limestone; so class quartzite-sandstone, its argillite included | UT_units.csv |
| can SGMC tell it apart | no: see above | measured |
| where, valley side | north side of Mount Olympus and Neffs Canyon, 40.650 to 40.667 N, 111.806 to 111.750 W; 1.90 km2 in ten polygons | [1] |
| what vv014 shows | 42 % of the faces over 50 deg, 70 % over 60 deg | rock-tintic, tintic.md |
| where, canyons | Big Cottonwood Canyon above the Mineral Fork tillite; gone at the divide to Little Cottonwood | [1], [4] |
| outline in the canyons | not found: USGS GQ-378 and GQ-379 are online as covers only, no polygons | |

## Table

| quantity | value | kind | source |
|---|---|---|---|
| rock | "Grayish-red to red-purple quartzite and argillite; quartzite is fine to medium grained with medium sorting, well bedded with common cross-bedding; locally the unit contains pebble conglomerate; the quartzite forms cliffs and ridges and the argillite forms slopes" | measured | [1] p. 19 |
| argillite | variegated red and green shale | measured | [5] |
| lower contact | unconformity on the Big Cottonwood argillite; tillite missing at Olympus | measured | [1] |
| upper contact | unconformity under the Tintic | measured | [1] |
| thickness, Sugar House | 250 to 365 m (800 to 1,200 ft) | mapper's estimate | [1] |
| thickness, Cottonwoods | 0 to 365 m | measured | [5] |
| thickness, form | 250 m | measured on Olympus by rock-big-cottonwood; range here: 13 to 270 m (5 to 95 % of cells) | |
| dip | 49.1 toward 341.9 (10 symbols on Olympus, col-rocks); all 16 symbols of the sheet 43.1 toward 346.5, dips 20 to 65; lidar facets 59.1 toward 337.1 (rock-tintic) | measured | [1] |
| slope | median 45 deg; over 50 deg 40 % (Tintic 28 %, Big Cottonwood quartzite 28 %, its argillite 1 %) | measured | [6] |
| rib to rib across the beds p10 / median / p90 | 12 / 28.5 / 61 m (320 ribs, 30 m strips along strike). Tintic by the same measure 14 / 33 / 70: spacing alone does not tell them apart | measured | [6] |
| rib height over the slot | 1.7 / 6.3 / 18.6 m | measured | [6] |
| argillite share | 0.20 | estimate; 16 to 23 % in the Sheeprock Mountains, one unit at the base (150 to 217 of 924 ft) | [7] |
| bed thickness, quartzite | 0.15 / 0.45 / 1.2 m | estimate: "well bedded" is all the map says | |
| bed thickness, argillite | 0.02 / 0.05 / 0.12 m | estimate ("thin, flaggy" in [7]) | |
| cross-beds | common | measured | [1] |
| cross-bed share 0.5, angle 12 to 25 deg | | estimate; set thickness not found | |
| pebble beds | local; lenses of white and purple quartzite cobbles and pebbles, some quartz and jasper (Sheeprock) | measured | [1], [7] |
| pebble share 8 % of beds, size 1 / 3 / 8 cm, cover 0.35 | | estimate | |
| joints | square to the beds, 0.2 / 0.6 / 2.0 and 0.3 / 0.9 / 2.7 m, open 1 to 30 mm | estimate; no count found | |
| fallen block, long axis | 0.3 / 0.8 / 2.2 m, axes 0.65 and 0.4, angular; argillite chips 0.04 / 0.12 / 0.4 m | estimate | |
| talus angle | not found | | |
| roughness over 1 m | 3 / 8 / 30 mm | estimate | |

## Colour, linear Rec.709

| surface | R / G / B | kind |
|---|---|---|
| fresh quartzite | 0.165 / 0.104 / 0.111 | derived: "grayish-red to red-purple" read as the mean of Munsell 5R 4/2 (0.169 / 0.103 / 0.100) and 5RP 4/2 (0.160 / 0.104 / 0.122); renotation data [8], C to D65. The chips are my choice, the map gives only words |
| weathered face, mean | 0.356 / 0.280 / 0.244 | measured in the laboratory on other pink to purple quartzites, `rock_quartzite_pink` |
| maroon bed | 0.165 / 0.104 / 0.100 | derived as above |
| pink bed | 0.393 / 0.314 / 0.272 | derived so that both kinds average to the weathered face |
| iron stain | 0.306 / 0.133 / 0.085 | measured, `rock_quartzite_red` |
| red argillite | 0.252 / 0.163 / 0.148 | measured, `rock_argillite_red` (one slate) |
| green argillite | 0.135 / 0.145 / 0.115 | estimate, same as Big Cottonwood's |
| maroon talus, with gaps and lichen | 0.134 / 0.110 / 0.073 | derived: air photo values of three patches over the tan talus, whose satellite reflectance is 0.193 / 0.146 / 0.091. A second calibration gives 0.67 of this, so the level is good to about a third |
| maroon share of beds per 25 m over the base | 0.14 0.20 0.21 0.20 0.18 0.14 0.12 0.11 0.13 0.16 | derived: dark red pixel share. The Tintic scores 0.08 by the same rule, so this is an upper bound |
| shares: fresh 0.04, stain 0.08, varnish 0.12, dark lichen 0.20, green lichen 0.06 | | estimate, chosen so that the mean stays within 10 % of the measured far colour. "Weathered rock is only slightly darker in hue than the fresh rock" [7] |

Do not trust the brightness of Mutual against Tintic in the photo: it changes sign with the pixel rule, because the Tintic
cliffs here face north and lie half in shade. The hue holds under both rules. A plain vegetation-index mask drops the
maroon talus (its near infrared is high, index 0.28), so index-based "bare rock" misses this rock.

## What one sees first, and the engine does not draw

- At 500 m: long ribs with dark or green slots between them, some of them maroon; purple talus fans beside tan ones.
- At 5 m: beds of different colour next to each other (pink, maroon), cross-beds, pebble lenses, flaky red and green argillite.
- The engine: one grey to buff quartzite for all of it, equal beds, no argillite.

## Wiring

```rust
// geology/src/lib.rs, formation table (code = class 2 or 4, the collector's formation number)
pub use forms::mutual::{FORMATION as MUTUAL, FORMATION_ARGILLITE as MUTUAL_ARGILLITE};
// once per seed
let ribs = forms::mutual::ribs(seed);
// z: height over the base (mm) = dot(n_bed, p - summit ground) * 1000 - OLYMPUS[0]
if let Some(b) = forms::mutual::bed_at(&ribs, z, seed) { /* b.rock.rgb() replaces the row's weathered */ }
```

Far view: `mean_rgb()`, or the two rows where the map separates slots. Talus under this band: `TALUS_MAROON` below the
maroon beds, else the row's mean. On loading the field: Mutual polygons before the SGMC label.

## Sources

1. McKean 2020, UGS Map 285DM, Sugar House quadrangle, [booklet and map](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.pdf) and [GIS data](https://ugspub.nr.utah.gov/publications/maps/m-285/m-285.zip); bedding symbols mostly from Crittenden 1965.
2. NAIP 2018, 0.6 m, read at 1.2 m through the Planetary Computer; satellite reflectance: the engine's HLS June composite.
3. [UGS Public Information 87](https://ugspub.nr.utah.gov/publications/public_information/pi-87.pdf), geologic guide to the central Wasatch Front canyons.
4. USGS Geolex, [Mutual](https://ngmdb.usgs.gov/Geolex/UnitRefs/MutualRefs_9470.html): read only as a search extract, the page refused the download.
5. [UGS Contract Report 93-1](https://ugspub.nr.utah.gov/publications/contract_reports/CR-93-1.pdf), column: "Medium to coarse-grained red to purple quartzite, varigated red, green shales", 0 to 1,200 ft.
6. 3DEP 1 m lidar 2023, tile x43y451, window 433700 to 435400 E, 4500005 to 4501950 N.
7. [UGS Bulletin 63](https://ugspub.nr.utah.gov/publications/bulletins/B-63.pdf), Sheeprock Mountains, p. 27 to 28: "Mutual(?)", 100 km south-west.
8. [Munsell renotation data](http://www.rit-mcsl.org/MunsellRenotation/real.dat).
