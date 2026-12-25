# Grass and sagebrush steppe through the year, northern Utah, 1,300 to 2,000 m

Scout-grassyear, 2026-12-25. "Mine" marks a number I computed tonight from open data; the rest I read in the source.

**What the engine should change**
1. **1 August is far too green.** `grass_cured` on swarm/autumn (01635a9e, ecology/src/phenology.rs:132) runs from day 200 to 288: 6% of the late June green has cured on 1 August. Measured: practically all of it. Use one curve: cured = smoothstep(98, 230, d). The merged base has no date in the grass at all.
2. **Slope and height shift that curve, aspect most:** d = day - 0.027 x (metres above 1,600) + 23 x (south part of the ground normal). North slopes cure 14 days after south slopes; the grass shader has no aspect.
3. **Grass is about twice too tall.** Bench tussocks reach 84 cm where plots hold 39 cm. Ungrazed bluebunch: leaves 16 cm, stalks 36 cm (engine 40 and 75 cm).
4. **The bench has too few openings.** Gaps over 25 cm take 13% of a line in the engine, 38% on plots; tussock feet cover 19%, measured 3%. The number of plants is right.
5. **Sagebrush on swarm/sage is twice too tall:** mean 85 cm, plots 40 cm. On 1 October rabbitbrush is gold and the grass is plain straw.

## When it is green

Dates are days of the year (176 = 25 June, 213 = 1 August, 274 = 1 October).

| Quantity | Value and spread | Place, season | Method | Source |
|---|---|---|---|---|
| Growth starts | 30 March to 8 April by species, snow gone 30 March | near Dubois, Idaho, 44.2 N, 1,676 m, 1941 to 47 | dated plants, 7 grasses | [3] table 1 |
| Green-up, 25% of the rise | median day 90 (71 to 102) | Onaqui, Utah, 1,655 m, 7 dated rises | camera greenness, grass region | [2] |
| Greenness by month, 0 dry to 1 peak | Mar 0.19, Apr 0.80, May 1.0, Jun 0.38, Jul 0.11, Aug 0.04 | same, 9 years, 2021 left out (camera colour jumped) | median, mine | [2] |
| Bluebunch wheatgrass | stalks 22 May, heads 14 June, flower 25 June, seed ripe 19 July, drying 8 July, dry 15 August | Dubois | dated plants | [3] |
| Sandberg bluegrass | heads 15 May, flower 5 June, drying 23 May, dry 9 July | Dubois | same | [3] |
| Ricegrass / needle-and-thread | flower 20 / 22 June, drying 3 July, dry 6 / 1 August | Dubois | same | [3] |
| Balsamroot | first bloom 9 May, full 25 May, dry 31 July | Dubois | same | [3] |
| Low rabbitbrush (*C. puberulus*) | first bloom 27 July, full 18 August, over 8 September | Dubois | same | [3] |
| Threetip sagebrush | first bloom 5 September, full 18, over 30 September | Dubois | same | [3] |
| Perennial grass plots: half cured / 80% cured | 2022: 162 (151 to 175) / 190 (176 to 206). 2023: 166 (161 to 182) / 194 (182 to 206) | 113 BLM plots, NW Utah | satellite NDVI at each plot, mine | [1][4] |
| Annual grass plots (cheatgrass) | 2022: 153 / 180. 2023: 162 / 172 | 92 plots | same | [1][4] |
| Sagebrush with grass | 2022: 178 / 209. 2023: 183 / 208 | 163 plots | same | [1][4] |
| North slopes cure later than south | 14 days, 12 of 12 pairs positive (6 to 26) | Antelope Island and south Salt Lake Valley, slopes near 18 degrees, 2021 to 23 | half-cured day of class medians, mine | [4] |
| Higher ground cures later | 2.7 days per 100 m, 6 site-years from -1.5 to +7.8 | same, flat ground, 1,340 to 1,780 m | mine | [4] |
| Autumn flush | NDVI Oct to Nov 0.3 to 0.5 in 2021 and 2023, 0.22 to 0.32 in 2022 | Antelope Island, mostly annual grass | mine; low sun may add to it | [4] |

## Colour from above

| Quantity | Day 125 | Day 176 | Day 213 | Day 274 | Source |
|---|---|---|---|---|---|
| NDVI, perennial grass plots, 2022 | 0.28 (0.23 to 0.34) | 0.21 (0.18 to 0.25) | 0.19 (0.17 to 0.21) | 0.19 (0.16 to 0.21) | mine [1][4] |
| NDVI, sagebrush with grass, 2022 | 0.30 (0.24 to 0.36) | 0.24 (0.20 to 0.33) | 0.22 (0.19 to 0.26) | 0.21 (0.18 to 0.23) | same |
| Red, green, blue, perennial grass, 2022 | .142 .119 .086 | .172 .135 .096 | .178 .137 .098 | .165 .128 .093 | same |
| Red, green, blue, sagebrush with grass, 2022 | .117 .101 .074 | .134 .111 .081 | .143 .112 .083 | .131 .102 .075 | same |
| Red, green, blue, Antelope south slopes | .131 .109 .072 | .162 .121 .083 | .164 .124 .086 | .175 .136 .095 | mine [4], first column day 120 |
| same, north slopes | .093 .084 .053 | .128 .100 .067 | .128 .099 .068 | .096 .077 .048 (low sun shade in it) | same |

These are whole 30 m cells with soil and shade in them, not leaf colours. The green share of a June picture shows in red over green (1.19 in May, 1.30 in August), not in brightness.

## Height, cover, gaps

BLM plots (AIM and LMF), 39 to 42.6 N, 111 to 114.6 W, 1,300 to 2,000 m, tree cover 3% or less, April to October, my statistics [1]. Median (quartiles).
Perennial grassland: shrubs under 5%, perennial grass 10% or more and above annual. Intact sagebrush: sagebrush 5% or more, annual grass under 5%, perennial 10% or more.

| Quantity | Perennial grassland (326) | Intact sagebrush (268) | Annual grassland (341) |
|---|---|---|---|
| Bare soil seen from above, % | 14 (7 to 24) | 15 (9 to 25) | 11 (5 to 20) |
| Foliar cover, % | 55 (43 to 68) | 56 (43 to 66) | 65 (49 to 78) |
| Perennial grass / annual grass, % | 41 (27 to 55) / 3 (0 to 13) | 30 (17 to 42) / 0 (0 to 2) | 6 / 43 (30 to 63) |
| Sagebrush cover, % | 0 | 18 (12 to 26) | 0 |
| Litter, any layer / on open ground, % | 56 (38 to 69) / 18 (9 to 29) | 54 (38 to 69) / 14 (8 to 20) | 63 / 14 |
| Biological crust, any layer, % | 0 (0 to 2) | 4 (1 to 12) | 0 (0 to 1) |
| Rock on open ground, % | 3 (0 to 11) | 5 (1 to 13) | 2 (0 to 9) |
| Plant bases, % | 2.7 (0.7 to 5.2) | 2.0 (0.7 to 4.7) | 0.7 (0 to 2) |
| Line in gaps 25 to 50 / 51 to 100 cm, % | 10 / 12 | 9 / 14 | 5 / 7 |
| Line in gaps 101 to 200 / over 200 cm, % | 7 / 0 (0 to 10) | 9 / 3 (0 to 8) | 5 / 3 |
| Line in all gaps over 25 cm, % | 38 (17 to 67) | 40 (19 to 57) | 26 (7 to 66) |
| Perennial grass height, cm | 39 (28 to 50) | 29 (22 to 38) | 34 (26 to 44) |

| Quantity | Value and spread | Place, season | Method | Source |
|---|---|---|---|---|
| Perennial grass height by month, grassland | May 30, Jun 39, Jul 40, Aug 45, Sep 43 cm | 55, 81, 87, 58, 31 plots | other plots each month, so partly place | mine [1] |
| Same, all sagebrush plots | Apr 14, May 26, Jun 27, Jul 28, Aug 29, Sep 25 cm | 18 to 282 plots | same | mine [1] |
| Sagebrush height | 40 cm (29 to 54), 10th to 90th percentile 22 to 67 | 1,032 plots | plot averages | mine [1] |
| Ungrazed bluebunch, end of season | leaves 16.4 cm (11 to 21), stalks 35.8 cm (18 to 46) | Dubois, 16 and 14 years | yearly means | [3] table 8 |
| Perennial grass plants | 27.8 per m2 (+/- 2.2), so a mean spacing near 19 cm | N Great Basin, Oregon, 1,500 m, early summer | counts, bluebunch the main species | [5] |
| Mean plant base from the two rows above | near 3.5 cm across, small bluegrass included | derived, mixes two regions | mine | [1][5] |

## Irrigated and mown

| Quantity | Value | Place, season | Method | Source |
|---|---|---|---|---|
| Irrigated pasture and hay, NDVI by month | Apr .46, May .60, Jun .63, Jul .64, Aug .68, Sep .67, Oct .63, Nov .51, Jan .35 | south Salt Lake Valley, 2,686 cells, 2021 to 23 | NLCD hay class, July and August above .55, mine | [4] |
| Mown park and golf, NDVI by month | Apr .51, May .66, Jun .69, Jul .68, Aug .72, Oct .71, Dec .57, Feb .41 | same, 7,070 cells | NLCD open developed, above .60, mine | [4] |
| Its red, green, blue on day 176 | pasture .078 .083 .049, lawn .070 .078 .042 | same | mine | [4] |
| Uncut height, irrigated grass | 46 cm (18 inches) or more by early June | Randolph, Utah, 1,920 m, 1998 | plots | [6] |
| Hay cuts | 10 June, 15 July, 14 September | same, 1999 | plots | [6] |

It never cures in summer: green over red stays above 1, dry steppe is at 0.75.

## The engine now

| Date | Engine: cured share of the living leaves (bench mix by crown area) | Measured share of the season's green that is gone |
|---|---|---|
| 25 June | 56% (species.rs, `cured_share`), fair | 61 to 65% (perennial plots) |
| 1 August | 56% merged base, 58% swarm/autumn | nearly all: NDVI at its summer floor (2022 plots) |
| 1 October | 56% merged base, 97% swarm/autumn | all, or fresh green shoots after a wet September |

- Two curves disagree: `stw_shrubs::grass_cured` (shrubs/src/lib.rs:97) says 100% on 1 August for the ground between shrubs, `stw_ecology::phenology::grass_cured` 6% for the tussocks on it. Rule 4 asks for one.
- `green_delay` (grass.slang:219 on swarm/autumn) starts at 1,750 m and knows no aspect.
- Placement measured like a plot (grass f63899a7, profile 0, 24 squares of 20 m, my Python port with its own random numbers, wind left out): 20 plants per m2 (18 to 24), pins hitting a blade 45%, bases 19%, gaps over 25 cm 13% (8 to 19), none over 1 m in the median line, tallest part within 15 cm 84 cm, leaves alone 46 cm.
- Sagebrush: `SAGE_H_M` 0.85 x (0.55 to 1.45) on swarm/sage b20395e0. valley-floor eadbef6f: 0.30 to 1.0 m, mean 0.53; its grass at 0.24 to 0.62 m fits the plots.
- The grass colour target is not June: the East Butte photos show rabbitbrush in flower, which means August or later. Red over green in the lower 40% of 13 of them: 1.00 to 1.51, median 1.37.
- Photos of 1 October 2012, Antelope Island: c28623138.jpg box 125,690 to 1255,840 red over green 1.27, no green pixel; c28658476.jpg box 50,730 to 1150,840 1.31, none; c28430963.jpg box 700,660 to 1270,840 rabbitbrush in full gold.

## Limits

- Plots and satellite see today's land: grazing, cheatgrass and seeded wheatgrass. An ungrazed 1847 valley may have stood taller, but the fenced Idaho plots did not. I read the BLM height as the tallest part near each point; I did not open the manual.
- NDVI is not a leaf count: half cured means halfway between spring peak and summer floor. 2023 was wet and late, and Wasatch 2023 has a weak signal.
- Not found: standing dead by month, measured tussock diameters, mown height by month. NRCS site descriptions answered with an error, NEON plant phenology with "access denied"; I used neither.

## Sources

[1] BLM AIM TerrADat and LMF: https://services1.arcgis.com/KbxwQRRfWyEYLgp4/arcgis/rest/services/BLM_Natl_AIM_TerrADat_Hub/FeatureServer and .../BLM_Natl_AIM_LMF_Hub/FeatureServer. Heights above sea level from Copernicus GLO-90.
[2] PhenoCam NEON.D15.ONAQ.DP1.00033, region GR_1000: https://phenocam.nau.edu/webcam/sites/NEON.D15.ONAQ.DP1.00033/
[3] Blaisdell 1958, USDA Technical Bulletin 1190: https://ageconsearch.umn.edu/record/157397/files/tb1190.pdf
[4] HLS v2.0, 30 m, https://planetarycomputer.microsoft.com (hls2-s30, hls2-l30), 2021 to 2023; land cover ESA WorldCover 2021 and NLCD 2021.
[5] Boyd and Svejcar 2011, J. Arid Environments 75, 734: https://osuseafoodlab.oregonstate.edu/sites/agscid7/files/eoarc/attachments/683.pdf
[6] Utah State University Extension 2000: https://extension.usu.edu/crops/research/grass-pasture-response-to-water-and-nitrogen.pdf
