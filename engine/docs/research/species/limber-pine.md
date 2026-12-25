# Limber pine (*Pinus flexilis*, PIFL2) on Wasatch ridges

Written 2026-12-25 by `sp-limber-pine`. Form in code: `layers/trees-conifer/src/forms/limber_pine.rs`. Not wired into the engine.

**What the engine draws today: a fir.** LANDFIRE community 37 ("Inter-Mountain Basins Subalpine Limber-Bristlecone Pine Woodland") goes to `SPRUCE_FIR` in `stand/src/lib.rs` `form_of`, and `stand/src/map.rs` then picks between subalpine fir and Engelmann spruce. `CONIFERS` holds no pine. The `PINE` form only catches other communities with "Pine" in their name, and no near tree or mapped tree uses it. Ridge crests in other communities also get only firs and spruce.

**measured** = a source or data set gives it. **derived** = computed from measured values, shown. **estimate** = my judgement, with photos where named.

## Sources

- **FIA**: Utah tree, plot and condition tables (FIADB, `$STW_DATA/raw/ecology/fia`), twelve Wasatch counties, 214 live limber pines with measured height. Own analysis 2026-12-24.
- **SR00**: [Schoettle and Rochelle 2000](https://research.fs.usda.gov/treesearch/52821), Am. J. Bot. 87:1797-1806, tables 4 to 6: 12 stands in Colorado and Wyoming. Means here are over the 11 stands at 2,450 to 3,328 m.
- **GDB**: [Gymnosperm Database](https://www.conifers.org/pi/Pinus_flexilis.php).
- **SIL**: [Silvics of North America, limber pine](https://research.fs.usda.gov/silvics/limber-pine).
- **PHOTO**: 24 whole trees within 60 km of 40.6 N, 111.6 W on iNaturalist (openly licensed), looked at by eye; 11 of them against the sky, silhouettes cut by a brightness threshold. Photographers choose lone, reachable, handsome trees: this sample says how open-grown trees look, not how common they are.
- **SITES**: 146 open, research-grade iNaturalist records of limber pine and 847 of the four other conifers in the same circle, on the 30 m Copernicus elevation model. Comparing species cancels most of the bias of where people walk, not the bias of which tree they photograph.
- **OPT**: [measured-optics.md](../measured-optics.md). **CA**: [crown-allometry.md](../crown-allometry.md).
- Not opened (site refused or was down): FEIS, Flora of North America, Carsey and Tomback 1994. Nothing here rests on them.

## Size and crown

| quantity | value | unit | status, source |
|---|---|---|---|
| height, stems over 12.7 cm, 10 / 50 / 90% | 6.4 / 11.3 / 16.5 | m | measured, FIA (201 trees) |
| height, all measured trees, 5 / 10 / 25 / 50 / 75 / 90 / 95%, max | 5.4 / 6.1 / 7.6 / 10.8 / 13.4 / 16.5 / 18.3, 21.6 | m | measured, FIA |
| trunk diameter, same percentiles | 11 / 13 / 16 / 25 / 42 / 64 / 82 | cm | measured, FIA |
| height from diameter | ln h = 0.687 + 0.496 ln d (m, cm), spread 0.23 | | derived, FIA fit |
| diameter over height | 0.0249 (0.0155 to 0.0441) | | measured, CA |
| height lost on a bare crest | up to 45 | % | estimate |
| crown radius in a stand | 0.187 h^1.03 | m | derived, CA (Bechtold 2004 equation on FIA trees) |
| crown width over height, lone tree, one stem | 0.73 (0.46 to 0.81, 6 trees) | | measured, PHOTO, by eye to about 10% |
| the same, several stems | 1.0 (0.73 to 1.3, 11 trees) | | measured, PHOTO, by eye, median |
| largest tree known, ridge south of Snowbird | 18.6 high, 14.6 wide, trunk 2.44 | m | measured, GDB |
| crown width over its largest at 95 / 90 / 80 / 70 / 60 / 50 / 40% of the height | .22 / .43 / .60 / .68 / .84 / .85 / .90 | | measured, PHOTO, medians (2 to 9 trees per height) |
| outline exponents | a 0.09, b 0.52 | | derived: least squares fit of those seven, worst miss 0.06 |
| radius gained per metre below the tip | 1.8 (firs in the engine 0.4) | m/m | derived: 0.22 of a 0.73 h wide crown at 5% below the top |
| sky seen through the upper crown | 0.25 (0.14 to 0.33 without two outliers, .36 and .54) | | measured, PHOTO, median of 11. An upper bound: sunlit bark counted as sky in some |
| crown ratio 10 / 50 / 90% | 50 / 85 / 95 | % | measured, CA. Lone trees in PHOTO are green to the ground |
| standing dead share over 12.7 cm; at 2,300-2,700 / 2,700-3,000 / over 3,000 m | .28; .24 / .26 / .35 | | measured, CA; FIA (62 live stems in the belts, so rough) |
| dead trees with a broken top | .04 (subalpine fir .27) | | measured, CA. Dead pines keep top and limbs |

## Stems and limbs

| quantity | value | status, source |
|---|---|---|
| places with several stems | 45% (22 to 73%) | measured, SR00 |
| stems per clump where several | 2 to 5, most often 3 or 4 | estimate from about 10 PHOTO trees with a visible foot |
| trunk | "straight to contorted" | GDB |
| limbs | "spreading to ascending, often persistent to trunk base" | GDB |
| limb angle above level where it leaves the stem | about 0 at the crown base, 50 deg at the top | estimate, PHOTO |
| ends of limbs | turned up, 53 deg on average in the form | estimate, PHOTO |
| limbs per whorl, spacing of whorls | 3 to 5, 0.34 m | estimate |
| silver limbs or a silver top on a living tree | 8 of 22 | measured, PHOTO, ridge trees by eye |
| dead limbs: stand / lone / wind-pruned | 8 / 10 / 30% | estimate |
| wind-pruned: limbs to the lee, stem bent over | windward reach 0.20 of leeward | estimate, 1 clear PHOTO tree on Mount Olympus |

## Needles, wood, cones

| quantity | value | unit | status, source |
|---|---|---|---|
| needles in a bundle | 5 | | measured, GDB |
| needle length in stands | 4.0 (3.4 to 4.4) | cm | measured, SR00. GDB gives 3 to 7 for the species |
| needle width | 1.0 to 1.5, used 1.25 | mm | measured, GDB |
| bundles per cm of twig | 12.5 (8.0 to 21.9) | | measured, SR00, this year's growth |
| needles per metre of twig | 6,250 | | derived, 12.5 x 5 x 100. An upper bound: older years lose some |
| **length of twig that carries needles** | **14.4 (7.2 to 20.9)** | cm | measured, SR00. All wood behind it is bare |
| yearly shoot growth | 1.33 (0.6 to 1.9) | cm | measured, SR00 |
| age of the oldest needles | 8.6 (6.0 to 9.8) | years | measured, SR00 |
| needle to twig angle | 40 | deg | estimate, PHOTO; GDB says "spreading to upcurved" |
| needle reflectance; transmittance | .082 .107 .042; .032 .042 .010 | | measured on other pines (OPT `needle_pine`: eastern white, red, pitch). No limber pine spectrum found |
| inner faces with pale bands | .095 .120 .065 | | estimate (GDB: "strong, pale stomatal bands") |
| old bark | .120 .110 .090 | | estimate: brightness between OPT `bark_pine` (.116 .090 .069) and its brightest sample, greyer as in PHOTO |
| smooth bark of limbs and young stems | .24 .22 .19 | | estimate: sunlit limbs are about 1.65 times as bright as old trunks in PHOTO, different exposures |
| wood radius where bark turns dark and plated | 4 to 12 | cm | estimate; GDB for the change itself |
| silver wood | .142 .105 .074 | | measured on weathered cedar (OPT `wood_weathered_grey`) |
| cones | 7 to 15, used 11, yellow-brown, hang | cm | length and colour measured, GDB; reflectance estimate |

## Where it grows

- **Belt**: plots with limber pine lie at 1,832 to 3,182 m, half of them at 2,481 to 2,805 m (72 plots, FIA, measured). SITES: 10 / 50 / 90% at 2,630 / 2,940 / 3,200 m. The core used is 2,480 to 3,080 m (derived, FIA 25% to 95%).
- **Share of the conifers over 12.7 cm**: 1.2% at 2,400 to 2,600 m, 4.7% at 2,600 to 2,800, 1.5% at 2,800 to 3,000, 5.1% at 3,000 to 3,200. By slope: 0 under 10 deg, 0.9% at 10 to 20, 4.6% at 20 to 30, 3.5% at 30 to 40. Facing south 5.1%, elsewhere 0.7 to 1.8% (FIA, measured; few plots with limber pine per class, so rough).
- **Ridges decide.** Share of limber pine among the conifer records above 2,200 m, by height over the 630 m neighbourhood in standard deviations: under -1: 0; -1 to -0.3: 6%; -0.3 to 0.3: 14%; 0.3 to 0.8: 29%; 0.8 to 1.3: 58%; over 1.3: 66% (SITES, measured). Logistic fit: odds times 4.4 per standard deviation (1.49 +- 0.17), times 1.6 from level to south (0.48 +- 0.16).
- `grows()` takes the average share from FIA and the ridge and south odds from SITES (derived). Its `ridge` of 1 means 1.5 standard deviations. Bare rock times 4 is an estimate; SIL: "most often found on rocky ridges and steep rocky slopes". At least 700 per mille in community 37 is an estimate too.

## Not found

Limber pine crown radius from lidar, branch angles, counts of stems per clump, a needle or bark spectrum, crown leaf area, share of flagged trees by exposure (the form uses up to half on a bare crest).

## What the tests show

`rustc --test` on the pod, 7 tests pass (2026-12-25): seven widths .22 .35 .53 .65 .74 .80 .84, gaps 0.29, width over height 0.73 and 1.05, 11,700 needle tufts for a lone tree of 5 to 10 m. They hold height percentiles, stem counts, the seven widths, gaps, limb curvature and `grows()` to this page, and the far cover and colour to the near form within 3%. Limits: the silhouettes come from the same photographs the outline was fitted to, so agreement there shows that the form carries the numbers, not that the numbers are right.

## Wiring

For `col-trees`, on the shared record of `forms/kind.rs`:

1. `near.rs`: add `KIND` to `CONIFERS` as kind 5 (4 stays the snag, so code that uses `CONIFERS.len()` as the snag must change: `map.rs` species choice, `shoots.rs` `grow` and the library loop). `spires.slang`: `OUTLINE` `float3(0.09, 0.52, M)` with M = 1.291, `CROWN_BASE` `float4(0.45, 0.15, 0.05, 0.03)`.
2. `TIP_SLOPE` per kind, 1.8 here, in `near.rs` and `spires.slang`. With 0.4 the crown becomes a cone again: this one matters most for the shape.
3. Open-grown variant: `radius_m(Shape::Open, n, h)`. `VARIANT_WIDTH` 1.4 gives 0.54 of the height, the photos 0.73 and 1.0. The 4.0 m cap in `crown_dims` and the 5.1 m the map can store both cut the largest trees.
4. `shoots.rs` `bough`: needles only on the last `live_m` of **every** twig, not of the bough: `let kind = |y: f32| if bare { Kind::Dead } else if y < l - sp.live_m { Kind::Bare } else { Kind::Live };`, and the same for second-order twigs.
5. Several stems and curved limbs: build `Bark` and `Axis` from `stems()` and the first-order limbs of `tree()`; its twigs and tufts can be cut into shoots directly.
6. `map.rs`: `if hash % 1000 < grows(..)` picks the kind before the fir and spruce choice; community 37 takes at least 700.
7. `shape(key, exposure)`: exposure from the same ridge measure. The local x axis is downwind.
