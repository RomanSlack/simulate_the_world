# Lodgepole pine (*Pinus contorta* var. *latifolia*, PICO) and ponderosa pine (*P. ponderosa* var. *scopulorum*, PIPO) of the Uinta

Written 2026-12-25 by `sp-lodgepole-ponderosa`. Form in code: `layers/trees-conifer/src/forms/lodgepole_ponderosa.rs`. Not wired into the engine.

**What the engine draws today: fir and spruce.** `CONIFERS` in `stand/src/near.rs` holds no pine. `form_of` in `stand/src/lib.rs` gives the `PINE` form only to communities with "Pine" in their name; spruce-fir and aspen-conifer communities, where the ecology layer's own table (`composition.csv`, community 10550) gives lodgepole 33% of the basal area, become fir and spruce.

**Where it matters: the Uinta, not the Wasatch front.** Of 7,733 live inventory trees in Salt Lake, Utah, Davis and Weber counties none is a lodgepole and none a ponderosa. Of 3,765 lodgepoles over 12.7 cm in the five Uinta counties none stands west of 111.25 W. East of that line lodgepole is more than half of all conifers. So nothing here belongs in a natural stand in the views of the Wasatch front; planted yard trees are another subject.

**measured** = a source or data set gives it. **derived** = computed from measured values. **estimate** = my judgement.

## Sources

- **FIA**: Utah tree, plot and condition tables (FIADB, `$STW_DATA/raw/ecology/fia`), newest visit of each plot, counties Summit, Duchesne, Uintah, Daggett, Wasatch: 5,096 live lodgepoles on 347 plots, 298 live ponderosas on 54 plots. Own analysis 2026-12-25. "Trees" means over 12.7 cm diameter unless stated. Percentiles are not weighted by plot expansion.
- **FVS**: crown width equations 10805 and 12205 (Crookston 2005) as coded in the [Forest Vegetation Simulator, vie/cwcalc.f](https://github.com/USDAForestService/ForestVegetationSimulator/blob/main/vie/cwcalc.f), the ones its Utah variant uses, applied to every FIA tree.
- **LIDAR**: [Ferrarese, Affleck and Seielstad 2015](https://www.silvafennica.fi/article/1106), table 2: 29 ponderosas scanned. Lodgepole was not scanned.
- **GDB**: Gymnosperm Database, [lodgepole](https://www.conifers.org/pi/Pinus_contorta_latifolia.php), [ponderosa](https://www.conifers.org/pi/Pinus_ponderosa.php), [older scopulorum page](https://www-archiv.fdm.uni-hamburg.de/b-online/earle/pi/pin/scopulorum.htm).
- **WIKI**: [Pinus ponderosa](https://en.wikipedia.org/wiki/Pinus_ponderosa), its table of subspecies means.
- **FEIS**: [lodgepole](https://research.fs.usda.gov/feis/species-reviews/pinconl), [ponderosa](https://research.fs.usda.gov/feis/species-reviews/pinpons) (first 100,000 characters of each). **SIL**: Silvics, [lodgepole](https://research.fs.usda.gov/silvics/lodgepole-pine), [ponderosa](https://research.fs.usda.gov/silvics/ponderosa-pine). **USU**: Utah State University, [lodgepole](https://extension.usu.edu/rangeplants/shrubs-and-trees/lodgepole-pine), [ponderosa](https://extension.usu.edu/rangeplants/shrubs-and-trees/ponderosa-pine). All of these were read through a page reader that answers questions, not word for word.
- **PHOTO**: openly licensed iNaturalist records within 110 km of 40.7 N, 110.4 W, looked at by eye: 8 whole lodgepoles, 10 whole ponderosas. Lone, handsome trees by the road: how open-grown trees look, not how common they are. Widths read to about 10%.
- **OPT**: [measured-optics.md](../measured-optics.md).
- Not opened: Flora of North America (refused), Schoettle 1994 on lodgepole shoots (abstract only, in a search result).

## Size and crown

| quantity | lodgepole | ponderosa | unit | status, source |
|---|---|---|---|---|
| height of trees, 5 / 10 / 25 / 50 / 75 / 90 / 95% | 8.2 / 9.5 / 11.6 / 14.0 / 16.5 / 18.9 / 20.4 | 6.4 / 7.0 / 9.1 / 12.2 / 16.5 / 21.0 / 22.6 | m | measured, FIA |
| tallest | 34.1 | 27.1 | m | measured, FIA |
| trunk diameter, same percentiles | 13 / 14 / 16 / 19 / 25 / 33 / 39 | 14 / 15 / 19 / 27 / 42 / 60 / 67 | cm | measured, FIA |
| diameter over height, 10 / 50 / 90% | .0106 / .0143 / .0214 | .0172 / .0242 / .0332 | | measured, FIA |
| height from diameter (cm) | ln h = 0.674 + 0.645 ln d, spread .24 | 0.080 + 0.717 ln d, .21 | m | derived, FIA fit |
| crown ratio (compacted), 10 / 50 / 90% | 18 / 35 / 65 | 35 / 65 / 80 | % | measured, FIA |
| crown ratio uncompacted, 10 / 50 / 90% | 25 / 50 / 85 | 65 / 80 / 93 | % | measured, FIA (2,314 and 170 trees) |
| crown radius in a stand | 0.145 h^0.73, spread .34 | 0.348 h^0.73, spread .22 | m | derived, FVS on FIA trees |
| crown width over height at 8-12 / 12-16 / 16-20 / 20-25 m | .16 / .13 / .14 / .14 | .37 / .34 / .32 / .30 | | derived, the same |
| crown width over height, lone tree | .36 (.20 to .58, 8 trees) | .52 (.33 to 1.15, 10 trees) | | measured, PHOTO, by eye |
| outline z^a (1 - z)^b, z from crown base to top | a .20, b .75 | a .182, b .463 | | lodgepole derived: fit of PHOTO medians below, worst miss .05; ponderosa measured, LIDAR (Montana) |
| lodgepole width over its largest at z .9 / .8 / .6 / .4 / .2 | .24 / .45 / .73 / .93 / 1.0 | | | measured, PHOTO, medians of 3 to 5 trees |
| height over which a crown closes | conical, pointed | rounded to flat with age | | GDB, FEIS, PHOTO |
| largest | | 44 m high, 16 m wide (Colorado) | m | measured, GDB |

## Stands

| quantity | lodgepole | ponderosa | status, source |
|---|---|---|---|
| stems per ha over 12.7 cm, 10 / 25 / 50 / 75 / 90% | 159 / 289 / 463 / 724 / 1,060 | 43 / 78 / 139 / 238 / 338 (all Utah, 183 stands) | measured, FIA conditions where the species has over half the basal area (217 lodgepole stands) |
| stems per ha under 12.7 cm, 25 / 50 / 75 / 90% | 297 / 741 / 1,330 / 2,670 | 0 / 148 / 593 / 1,480 | measured, FIA |
| basal area, 10 / 50 / 90% | 4.5 / 17 / 33 | 4.5 / 13 / 24 | m2/ha, measured, FIA |
| spread of tree height within a stand (standard deviation over mean) | .15 (.09 to .24) | .23 (.13 to .35) | measured, FIA (153 and 68 stands with 8 or more trees) |
| crown ratio by stand density: thinnest to densest quarter (medians 297, 470, 681, 1,090 stems per ha) | 50 / 45 / 35 / 28% | 55 / 55 / 55 / 50% | measured, FIA |
| mean diameter, the same quarters | 22.5 / 24 / 19 / 18 cm | 41 / 36 / 32 / 28 cm | measured, FIA |
| mean height, the same quarters | 14.1 / 15.2 / 14.3 / 14.6 m | 18 / 16 / 13 / 13 m | measured, FIA: density hardly changes lodgepole height |
| standing dead share of stems, all; stand 10 / 50 / 90% | .29; 0 / .15 / .47 | .09; 0 / 0 / .20 | measured, FIA |
| standing dead with a broken top | .04 | .07 (27 trees) | measured, FIA |
| stand age, 10 / 50 / 90% | 20 / 95 / 168 | 10 / 87 / 180 (all Utah) | years, measured, FIA |
| very dense "doghair" stands | whiplike stems, tuft at the top | | FEIS |
| share of trees with closed cones in Utah | not found | | |

## Limbs, bark, needles

| quantity | lodgepole | ponderosa | status, source |
|---|---|---|---|
| limbs per whorl | 3 to 5 | 3.0 +- .17 | lodgepole estimate; ponderosa measured, WIKI table (GDB 3 to 6 for the species) |
| limb angle above level | "mostly horizontally spreading"; 5 base, 45 top | 40 +- 2.3 on young trees; 0 base, 45 top | words GDB, 40 measured (WIKI: 50 from vertical); rest estimate, PHOTO |
| whorl spacing | .25 m | .35 m | estimate |
| dead limbs under the crown | stay for years, thin | few, stout; clear bole 3.5 m in 250-year-old stands | FEIS and SIL; Idaho for the bole |
| bark | thin (0.6 cm; .3 cm above 2,100 m), scaly, grey to red-brown, not furrowed | 8 cm on old trees; young dark, old orange to yellow plates with black cracks | FEIS, GDB, WIKI |
| bark reflectance, old | .150 .122 .095 | .224 .194 .167 | lodgepole estimate (OPT `bark_pine` .116 .090 .069 is other pines, PHOTO looks paler); ponderosa measured, OPT `bark_ponderosa` |
| inner bark, scales | .220 .130 .080 | .300 .170 .095 | estimate, PHOTO |
| bark of young stems | .150 .122 .095 | .085 .072 .060 up to about 20 cm, plates from about 45 cm | estimate, PHOTO; the change itself GDB |
| needles in a bundle | 2 | 2.6 +- .06 | measured, FEIS; WIKI table |
| needle length | 5 to 8, FEIS and USU 5; used 5.5 | 11.2 (9.2 to 14.4) | cm, measured |
| needle width | 1.4 to 2.5, used 1.6 | 1.2 to 2, used 1.5 | mm, measured, GDB |
| age of the oldest needles | 4 to 8 | 5.7 | years; lodgepole from a search summary of Oregon State's plant page, not opened; ponderosa WIKI table |
| length of twig that carries needles | 20 | 18 | cm, estimate, PHOTO: bottlebrush against pompon |
| needles per metre of twig | 1,800 | 1,600 | estimate |
| needle to twig angle | 45 | 50 | deg, estimate, PHOTO |
| width of a tuft | .078 | .17 | m, derived: 2 l sin(angle) |
| **needle reflectance** | **.112 .148 .050** (this year's .120 .163 .049) | **.109 .128 .067** | measured, OPT `needle_lodgepole_old`, `_new` (Montana), `needle_ponderosa` |
| needle transmittance | .032 .042 .010 | same | measured on other pines, OPT `needle_pine` |
| whole forest from the air | .029 .026 .014 | not found | measured, OPT `canopy_lodgepole`. A check for the renderer, shadows included |
| cones | 2.5 to 5, used 4, most bent back along the twig, stay for about 15 years | 5 to 9, used 7.1 | cm, measured, GDB, FEIS |

Lodgepole is the yellower tree: green over blue is 3.0 against 1.9 for ponderosa and 2.7 for the engine's fir and spruce needles (.068 .089 .033), and its needles are 1.65 times as bright as theirs.

## Where they grow

Share of the conifers over 12.7 cm (junipers and pinyons left out), five Uinta counties, measured, FIA:

| elevation from (m, 200 m steps) | 2,000 | 2,200 | 2,400 | 2,600 | 2,800 | 3,000 | 3,200 | 3,400 |
|---|---|---|---|---|---|---|---|---|
| lodgepole | .003 | .023 | .29 | .54 | .62 | .47 | .23 | .01 |
| ponderosa | .07 | .27 | .13 | .003 | 0 | 0 | 0 | 0 |
| plots | 42 | 64 | 111 | 135 | 185 | 120 | 79 | 4 |

| longitude (W) | 109.0 | 109.25 | 109.5 | 109.75 | 110.0 | 110.25 | 110.5 | 110.75 | 111.0 | 111.25 | 111.5 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| lodgepole | 0 | .01 | .56 | .66 | .51 | .50 | .60 | .39 | .23 | .07 | 0 |
| ponderosa | 0 | .10 | .11 | .04 | .01 | .07 | .001 | .001 | 0 | 0 | 0 |

Slope and aspect, lodgepole: under 10% slope .65, else north .38, east .31, south .45, west .42. Ponderosa: .03, .01, .04, .03, .02. Plots with lodgepole: 2,620 to 3,210 m (10 to 90%); with ponderosa 2,130 to 2,620 m. The products in `share()` multiply the odds of these tables (derived); elevation, longitude and slope are not independent, so single places can be off by a tenth or more.

## Not found

Silhouettes measured by instrument for lodgepole, bark spectrum of lodgepole, needles per length of twig and length of needled shoot for either species (Schoettle 1994 has them for lodgepole), limb angles of grown trees, the share of closed-cone lodgepoles in Utah, any ponderosa in an inventory plot of the Wasatch front.
