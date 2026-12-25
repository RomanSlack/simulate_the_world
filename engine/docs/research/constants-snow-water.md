# Constants of snow, ice and water without a source (src-snow, 2026-12-25)

Numbers that decide the look in `snow-ice`, `water-lakes`, `water-rivers` and `ocean`, where neither code nor README names a
source, or where the source is named but the value is marked unfitted. Code of swarm commit 6d547165. No engine value was changed.
Tags: **[M]** measured data, computed here from the opened paper or its data file; **[P]** number read in the opened paper;
**[C]** calculated here from the engine's formula. No pictures were rendered: "in the picture" is a judgement, not a test.
Tables that exist already and are not repeated: snow line, melt-out, melt per degree, shedding slope and cover against depth in
`snowline-wasatch.md` (branch scout-snowline); light over snow in `light/season-winter.md` (branch season-winter); creek slopes,
whitewater and turbidity in [creek-surface-optics.md](creek-surface-optics.md); lake ice in [lake-ice.md](lake-ice.md).

## 1. Outside the measured range, worst first

| # | What, where | Engine | Measured, place | In the picture |
|---|---|---|---|---|
| 1 | Lake ice: `water-lakes/src/pass.rs:718` | none on any date unless `STW_LAKES_ICE` is set by hand | Ice-on about 3 to 5 December, ice-off 21 May (2020) and 3 July (2019), means of 15 lakes in the Sierra Nevada and Klamath Mountains [1]; Green Lakes, Colorado, 3,425 to 3,620 m: free of ice 121 days a year [2] [P] | Tarns are dark open water in a white winter cirque. From December to May they should be white or grey ice |
| 2 | Boot print depth: `snow-ice/shaders/bed.slang:39` | 1.6 to 3.4 cm, times load, at most 4.8 cm [C] | Skis 65 to 70 mm wide sink 42.4 / density at 30 cm (m): 0.42 m at 100 kg/m3, 0.21 m at 200; r = 0.72, 233 slabs, Columbia Mountains [3]. No boot data opened; a boot presses harder than a ski | Prints in new snow look like prints on a dusted path: no walls, no blue shade inside. Right only on crust or packed snow |
| 3 | Dust, darkest old snow: `snow-ice/src/lib.rs:38` `ALBEDO_AGED` | 0.75 to 0.765, no dust | Broadband albedo (0.285 to 2.8 um) 0.3 when the dust layers met at the surface, end of April and mid May 2013, Senator Beck, Colorado, the dustiest year of that record, 2005 to 2013 [4]. Not a target for the engine's three channels, which are visible light only. At Alta, dust took up to 95 W/m2 more on 20 May 2017 [5] [P] | Late spring snow is too clean and bright; it should be tan in patches. `ship-snow` adds dust; its floor is about 0.56 green [C], load is an estimate |
| 4 | Snow a crown can hold: `storm.rs:7` `CAPACITY` | 3.5 mm water | 4.3 (spruce) to 4.8 mm (pine) **per unit of leaf area index** at 100 kg/m3, eqs. 11 and 12 of [6]; the paper's own runs use 15 mm. Saskatchewan and Schmidt and Gluns' branches [P, C] | Crowns count as full after 8 mm of snowfall (3.5 / 0.44), about 8 cm of powder; small storms whiten them too much, large ones load them too little |
| 5 | Rain or snow: `storm.rs:89` `snow_share` | half at 0.5 C, all rain from 2 C | Half at 1.0 C (mean of 6,883 stations); 0.7 C at 90 to 100% humidity, 1.4 at 80 to 90%, 2.2 at 70 to 80%; 1.3 C at 80 to 90 kPa (our valley), 1.7 at 70 to 80 kPa (our peaks); highest in dry uplands such as the Rockies [7] [P] | Storms near freezing rain out too low down. The white line on the mountains sits roughly 100 to 200 m too high (0.8 to 1.2 C at 6.5 C/km) |
| 6 | Old clean snow, green: `lib.rs:38, 41`, tau 5 days | 0.82 at 12 days, 0.79 at 30 [C] | 0.951 at 500 nm for a month-old cold pack 19 cm deep, 0.894 for 14 cm, both on a black plate (deep snow is a little brighter), Hanover, New Hampshire [8]; whole-PAR 0.74 to 0.92 for winter snow on seven Finnish and Estonian lakes [9] [P] | Cold January snow a week or more after a storm is 0.1 to 0.15 too grey. Outside [8], inside [9]. Also used for all ground without age data (`snow.slang:256`, 12 days) |
| 7 | Direction of reflection, `snow.slang:527` `spread` 0.42 | see section 2 | 95 sun angles, Dome C, Antarctica [10] [M] | Sun 60 to 74 from zenith: toward the sun up to 19% too bright; away from the sun 14 to 26% too dark at a view of 67.5 |
| 8 | Bed of the Great Salt Lake: `water-lakes/src/pass.rs:518` | 0.32 / 0.30 / 0.26 | Wet ooid sand 0.58 to 0.68 red, 0.46 to 0.58 green, 0.40 to 0.54 blue (axis ranges of fig. 5, three grain sizes, laboratory) [11]. Marine ooids; the lake's may be darker. An upper bound: the sand came from Cat Cay, Bahamas, and was bleached 24 h in hypochlorite, which removed organic coatings [11] | Shallow margins too dull; clean oolite shoals should glow turquoise |
| 9 | Snow depth that hides flat ground: `snow.slang:371`, scale 28 mm (storm path) | 1 / 2 / 5 cm hide 30 / 51 / 83% | 42 to 62 / 60 to 77 / 82 to 91% of the brightness of deep snow, from the measured scattering and extinction of four packs [8] [M, C] | First centimetre of a storm shows too little. Only for level bare soil: over a whole kilometre the cover is too high instead (`snowline-wasatch.md`, section 4) |

## 2. How snow throws light back, 600 nm, flat snow

Reflectance divided by the mean over all directions; relative azimuth 0 looks toward the sun. Engine: `snow.slang:521 to 556`
without relief and grain noise, 10% sky light. Measured: median and range of all scans within a few degrees of the sun angle [10].

| Sun from zenith | toward sun, view 52.5 | toward sun, 67.5 | toward sun, 82.5 | from above, 7.5 | away from sun, 67.5 |
|---|---|---|---|---|---|
| 59.7 measured | 1.05 (1.05 to 1.12) | 1.13 (1.12 to 1.24) | 1.27 (1.21 to 1.43) | 0.96 | 1.05 (0.98 to 1.06) |
| 59.7 engine | 1.16 | 1.28 | 1.51 | 0.99 | 0.90 |
| 73.7 measured | 1.04 (1.04 to 1.06) | 1.35 (1.32 to 1.36) | 2.31 (2.21 to 2.35) | 0.90 | 1.12 (1.10 to 1.14) |
| 73.7 engine | 1.17 | 1.58 | 2.45 | 0.98 | 0.83 |
| 80.8 measured | 1.16 (1.10 to 1.21) | 1.78 (1.64 to 1.86) | 3.99 (3.60 to 4.29) | 0.85 | 1.02 (0.97 to 1.05) |
| 80.8 engine | 1.24 | 1.81 | 3.39 | 0.97 | 0.80 |

- The shape is right in kind. README's "factor 2 to 3 at 60 to 80 degrees" holds only for views within about 8 degrees of the surface.
- The missing part is the bright side away from the sun. The paper puts it down to small wind ridges that turn lit faces to the
  viewer. The engine's relief may give some of it back; not tested. Alpine snow after a calm storm is smoother than Dome C.
- Cheapest trial: fade the darkening on the side away from the sun and take the same amount off the bright side, so that the mean over a
  ring stays 1. Then compare both sides again with the table.

## 3. Inside the measured range

| What, where | Engine | Measured, place |
|---|---|---|
| Fresh snow albedo, `lib.rs:34` (source named) | 0.94 / 0.955 / 0.96 | 0.95 peak visible, Hanover; about 0.04 higher in Antarctica [8] |
| Density of new snow, `storm.rs:38` | 78 kg/m3 at -8 C and 3 m/s, 126 at -2 C and 5 m/s; floor 62 | Site means 72 to 103, all days 10 to 257, 72% of days 50 to 100, six sites in Colorado and Wyoming [12]. Below 62 never happens in the engine; about 5% of days are under 40 |
| Share caught by crowns, `storm.rs:31` | 0.44 | 0.79, 0.76 and 0.31 of the event at three forest sites, Oregon [13] |
| Wind that starts drift, `storm.rs:198` | 6.7 m/s dry, 8.9 wet | Dry snow stays flat only below 6.4 +- 2.2 m/s, Niwot Ridge, Colorado [14]. Wet: not opened, see section 4 |
| Ripples, `lib.rs:73`, 0.25 m wave | about 6 mm crest to trough [C] | 5 to 20 mm at 10 to 25 cm [14]: low end. Ours have no wind direction, real ones do |
| Drifts, same constant, 8 to 16 m wave | 9 to 16 cm [C] | Dunes 7 to 54 cm high [14]; snow waves 5 to 15 m apart (quoted there) |
| Bare lake ice, `lake_ice.slang:106, 116` | loses 1 to 5 per m; whitest about 0.47 x colour | 1 to 5 per m, reflectance 0.1 to 0.4 [9]. Pure ice: 0.003 / 0.052 / 0.21 per m at 450 / 550 / 630 nm [15]; ours is grey, so thick clear ice lacks its blue-green tint |
| Wet snow, `snow.slang:476` | 0.955 new to 0.785 after 6 days, soaked [C] (the water alone: times 0.922) | 0.918 to 0.788 at 500 nm from 12 to 18 January 1996, dry to melting [8] |
| Snow on lake ice, `lake_ice.slang:130, 133` | 42 per m two-way; 0.84 to 0.90 | 14 to 25 per m one-way, 0.74 to 0.92 [9] |
| Mirror of ice facets, `snow.slang:545` | 0.0184 | 0.0181 from n = 1.311 [15] |
| Colour of tarn water, `iop_sets.json:51` | 0.2 per m at 440 nm for each mg/L carbon | 0.20 to 0.27 in the four clearest of the lakes listed, up to about 1.1, north-east and upper mid-west USA [16]: lowest end, right for clear lakes; none is alpine |
| Dense foam on creeks, `rivers.slang:698` | 0.40 / 0.43 / 0.43, thin foam half | About 0.50 and nearly flat for thick fresh whitecaps [17]; steep creeks as a whole 0.1 to 0.4 (quoted in [18]) |
| Foam onset, `water-rivers/src/pass.rs:41` | 0.02 W/kg | 0.02 m2/s3 as quoted in [19]; the original (Ulseth 2019) was not opened. A gas exchange limit, not a measured first sight of white |

Named in README and code, not opened again here: Cox and Munk 1954 (`brdf.rs:33`, 0.003 + 0.00512 W in sum), Pope and Fry 1997
(`tables.rs:12`), Wiscombe and Warren 1980, Warren 1982.

## 4. Not found

- **Sparkle:** facets per m2 (3 million, `snow.slang:172`) and spread of their tilt (0.6). No count from a photo or in the field found.
- **Tails and mounds behind grass** (`lib.rs:90 to 96`: 12 H, 0.4 H, 0.3 H): only fence data, already named in the code.
- **Darkening of trodden snow** (12 / 9 / 5%, `snow.slang:475`).
- **Ice thickness in Utah.** Late March series exist for Green Lake 4, Colorado, but [2] prints them only as a figure.
- **Whitecaps:** ocean README gives 3.84e-6 U^3.41, yet no shader draws them, on sea or lake. By that formula 0.01 to 0.04% at the
  June winds in use (2.6 to 3.9 m/s), so nothing is missing on a calm day, but 1% at 10 m/s and 4% at 15 are. Neither the formula's paper
  nor Monahan 1969 (fresh water) could be opened.
- **Creeks:** slope variance of short waves (0.001, `river_surface.slang:29`), bubble extinction (3.4 per m, `rivers.slang:680`), colour
  by dissolved matter. **Lakes:** gust strength (0.6, `pass.rs:38`), rock bed of tarns (0.12, `:520`), wet shore (keeps 0.48, `lakes.slang:494`,
  the comment there says 0.55), ripple slope from rain (0.0018, `:666`).
- Li and Pomeroy 1997 (drift limits) and Storck 2002 (interception) refused automated reading; only citations of them were seen.

## 5. Sources, all opened

[1] [Smits 2021](https://tahoe.ucdavis.edu/sites/g/files/dgvnsk4286/files/inline-files/JGR%20Biogeosciences%20-%202021%20-%20Smits%20-%20Winter%20Climate%20and%20Lake%20Morphology%20Control%20Ice%20Phenology%20and%20Under%E2%80%90Ice%20Temperature%20and.pdf).
[2] [Christianson 2021](https://www.colorado.edu/lab/johnson-laboratory/sites/default/files/attached-files/christianson_et_al._2021_ice.pdf). [3] [Jamieson and Johnston 1998](https://doi.org/10.3189/1998AoG26-1-296-302).
[4] [Skiles and Painter 2017](https://doi.org/10.1017/jog.2016.125). [5] [Skiles 2018](https://iopscience.iop.org/article/10.1088/1748-9326/aaefd8). [6] [Hedstrom and Pomeroy 1998](https://research-groups.usask.ca/hydrology/documents/pubs/papers/hedstrom_pomeroy_1998.pdf).
[7] [Jennings 2018](https://pmc.ncbi.nlm.nih.gov/articles/PMC5861046/). [8] [Perovich 2007](https://doi.org/10.3189/172756507782202919), table 1. [9] [Lei 2011](https://doi.org/10.3176/earth.2011.1.05).
[10] Hudson 2006, [paper](https://atmos.uw.edu/~sgwgroup/DC/pubs/brdfPaper/HudsonEtAl2006.pdf) and [data, brdf.txt](https://atmos.washington.edu/~sgwgroup/DC/data/brdfPaperMaterial/). [11] [Zhang, Voss and Reid 2003](https://web3.physics.miami.edu/~voss/ken/RefPapers/048_ZVR_LO_2003.pdf).
[12] [Judson and Doesken 2000](https://climate.colostate.edu/pdfs/Judson_Doesken_DensityFreshFallenSnow_BAMS.pdf). [13] [Roth and Nolin 2017](https://hess.copernicus.org/articles/21/5427/2017/). [14] [Kochanski 2019](https://tc.copernicus.org/articles/13/1267/2019/).
[15] Warren and Brandt 2008, [table](https://atmos.washington.edu/ice_optical_constants/IOP_2008_ASCIItable.dat). [16] [Reche 1999](https://www.caryinstitute.org/sites/default/files/public/reprints/Reche_et_al_1999_Biogeochem.pdf), table 1. [17] [Dierssen 2019](https://www.frontiersin.org/articles/10.3389/feart.2019.00014/full).
[18] [Dufficy 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11598200/). [19] [PMC9285787](https://pmc.ncbi.nlm.nih.gov/articles/PMC9285787/).
