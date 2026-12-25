# Subalpine fir (*Abies lasiocarpa* var. *bifolia*, ABLA) in the Wasatch

Written 2026-12-24 (sp-subalpine-fir). Form and tests: `layers/trees-conifer/src/forms/subalpine_fir.rs`. **M** measured (the source gives it), **D** derived (sum shown), **E** estimate. Flora of North America (FNA) treats the Rocky Mountain tree as *Abies bifolia*; its numbers are used here, not those of the coastal *lasiocarpa* (needles 18 to 31 mm).

## Size and place

| quantity | value | | source |
|---|---|---|---|
| height of stems over 12.7 cm DBH, 10 / 50 / 90% | 8.8 / 14.0 / 22.6 m; 99% 29.6 m; tallest 37.8 m | M | FIA Utah, 12 Wasatch counties, n 3,023 [1] |
| same, west of 111.2 W, by elevation (m) | 2,400 to 2,600: 9.1 / 15.2 / 25.0; 2,600 to 2,800: 8.7 / 14.3 / 22.1; 2,800 to 3,000: 8.2 / 12.5 / 19.5 | M | [1], n 658, 415, 168 |
| elevation of those stems, 2 / 25 / 75 / 98% | all 12 counties 2,195 / 2,502 / 2,923 / 3,231 m; west of 111.2 W 2,097 / 2,408 / 2,643 / 2,902 m | M | [1]; no plot above 2,990 m in the west, so its treeline is not sampled |
| timberline, Utah with Colorado and Wyoming | 3,505 m; usual belt 2,743 to 3,353 m | M | Silvics [2] |
| closed-forest size | 14 to 30 m tall, 30 to 61 cm DBH | M | [2] |
| crown radius, base, outline, DBH over height | as in near.rs | M | `docs/research/crown-allometry.md`; not redone |
| young stems (2.5 to 12.7 cm DBH), height 10 / 50 / 90% | 2.4 / 3.7 / 6.7 m, by stems | M | [1], n 1,048 |
| young stems per stem over 12.7 cm | 379 / 145 per ha = 2.6; seedlings 1,158 per ha | D | [1], 422 plots with ABLA |

## Groups

| quantity | value | | source |
|---|---|---|---|
| layering in closed forest | "of minor importance"; frequent where the species is a pioneer | M | [2] |
| treeline tree groups that are clonal; of those, fir | 60 to 70% (abstract: over 70%); 65% | M | Holtmeier and Broll 2017, Front Range [3] |
| distance of a layer from its mother | about 1 m | M | [3] |
| stems in one group, area | 80 and more on about 16 m2; the one dug up: 15 living stems, up to 5.5 m tall, 7 to 13 cm thick | M | [3] |
| layer stems in the middle of the ecotone | up to 6 m tall | M | [3] |
| shape | sheltered: round, tallest in the middle; wind-swept: wedge with the low edge to windward, hedges along the wind, triangular or fan-like mats | M | [3] |
| tree island: vertical stems, density | 9 to over 120; 1.8 +- 1.2 per m2 | M | Walters and Smith 2012, 40 islands, Wyoming [4] |
| krummholz mat: vertical stems, density | 2 to 18; 0.5 +- 0.4 per m2 | M | [4], 50 mats |
| mat height | about 0.6 m [3]; wind krummholz 1 to 2 m [2] | M | |
| groups that bear cones | islands 95%, mats 32.7% | M | [4] |
| groups with a second tall stem | forest 30%, open 50% | E | about 12 of the 25 photos in `$STW_DATA/bench/refs/heldout/trees-conifer`, counted by eye on small copies; photographers favour lone groups |
| skirt stems per group | forest 1.3 (half of the 2.6 above), open 4.3 | E | |
| length over width of windy islands, mat fan 0.9 wide per length | 1.6 to 3.2 | E | |
| reach of flagged boughs by height above snow | `flag_reach` | E | [2] gives the timberline shrub form only |

## Boughs

| quantity | value | | source |
|---|---|---|---|
| attitude | "diverging from trunk at right angles, stout, stiff"; no droop named (FNA names it for balsam and white fir) | M | FNA *A. bifolia* [5] |
| open-grown | lower branches kept, "often droop and extend down to the ground" | M | FEIS [6] |
| chord above horizontal: crown base, 1/4, 1/2, 4/5 | -13, +2, +14, +25 deg | E | set by eye against photos abla-03, 08, 10, 24 (lower boughs -20 to +15) |
| engine today, crown base, 1.45 m bough | fir **-32**, steepest part -44; spruce -31 | D | `bough()` with `habit()`, random terms at their mean |
| whorl spacing, boughs per whorl, twig spacing, missing share | engine's | E | not found |

## Needles, cones, bark

| quantity | value | | source |
|---|---|---|---|
| needle | 11 to 25 x 1.25 to 1.5 mm, spiralled and turned upward; light to bluish green above, usually glaucous | M | [5]; FEIS gives 25 to 30 mm for the species at large |
| needles, one-sided area per m of sun shoot | 2,020 per m; 0.0334 m2 per m | M | Sanchez et al. 2016, as read in the layer README |
| mean needle | 14 mm (0.0334 / 2,020 / (0.85 x 1.375 mm)); form: 16 mm, area 12% high at most | D | 0.85 (needle over its rectangle) is E |
| angle to the twig, share turned up | 55 deg, 15 of 16 | E | |
| cone | 5 to 10 x 3 to 3.5 cm, upright, dark purple-blue to greyish purple | M | [5]; "erect and singly on the uppermost branchlets" [2] |
| crop | good to heavy every 3 years, light or none between; 20 to 49 a tree is medium, 100 and more very heavy | M | [2] |
| cones only above | 0.80 of the height | E | photos abla-03, 19 |
| on the tree | open mid-August to mid-October, seed ripe mid-September to late October; then they fall apart | M / E | dates [2]; `cone_left` curve E |
| needle reflectance and transmittance | .065 / .088 / .033; .017 / .025 / .000 (balsam fir) | M | `measured-optics.md`; the engine's gloss-free .054 / .075 / .034 is inside its spread |
| bark | grey, thin, smooth, resin blisters; furrowed and scaly in age | M | [5], [6]; engine has all three; no spectrum found |

## Fir or spruce

- **From 500 m:** width over height at 18 m .16 against .26 (measured, already drawn); fir in tight groups with a skirt, ending in a thin spike. Not colour: measured needle spectra differ by 3 to 9%.
- **From 50 m:** fir boughs stiff and near level, spruce boughs hanging with upturned ends and curtains; fir cones upright and purple in late summer only, spruce cones hanging and tan; smooth grey bark against purplish-brown scales.

## Wiring (for col-trees)

1. `near.rs`, `CONIFERS[SUBALPINE_FIR]`: `angle_top: 32.0, angle_base: -10.0, needle_m: 0.018`.
2. `shoots.rs`, `habit`: `2 => Habit { sag: 0.25, lift: 0.40, spacing: 0.043, hang: 0.05, live_m: 1.7 }`.
3. `shoots.rs`, `specs`, row 2: transmittance `[0.017, 0.025, 0.000]`, length `0.018`, width `0.0014`, needles per m `2020.0`. The live shoot loses about 33% of its needle area (0.025 x 0.0016 x 1,900 to 0.018 x 0.0014 x 2,020): check that crowns do not get thin.
4. `near.rs` `needle_m` also feeds `silhouette()` in `shoots.rs`: 1.1 x 0.032 + 0.002 = 0.037 m2 per m today, 0.022 with 0.018, measured 0.0147 to 0.0164 (layer README). So the crown core sheds too many needles today.
5. Fir cones in `grow`: `p.z > h * 0.80`; radius in `shoots.slang` `R = 0.013` to `0.0163` for the firs. Count and season (`cones`, `cone_left`) need a per-instance number: later.
6. Groups: for each living fir of the map, `group(address, seed, Forest or Open, height_m, false)` and add stems 1.. as extra near trees, as `apps/stw/src/alpine.rs` `add_islands` does. Rotate x to downwind. A far view with one crown per group widens its radius by `sqrt(AREA_FOREST or AREA_OPEN)`; without that the groups lose cover at the handover.
7. `ecology/src/alpine.rs` `islands`: 2 to 12 stems, for example 8 stems 10 m tall within 3.8 m = 0.18 per m2, a tenth of the measured 1.8. `group(.., Island, top, windy)` replaces the inner loop; keep the first 24 stems (tallest first) if the cost is too high.
8. Mats and flags need a wide, low archetype and a lee-only one. Variant 3 scaled to 0.6 m gives tiny needles: do not use it for mats.

## Sources

1. USFS FIA DataMart, Utah: TREE, PLOT, SEEDLING (local copy, `$STW_DATA/raw/ecology/fia`), read 2026-12-24.
2. Alexander, Shearer and Shepperd, Silvics of North America: [subalpine fir](https://research.fs.usda.gov/silvics/subalpine-fir), read through a page summary with quotes.
3. Holtmeier and Broll 2017, Trees 31: 953-965, [full text](https://par.nsf.gov/servlets/purl/10047456).
4. Walters and Smith 2012, ESA abstract PS 80-164, [page](https://eco.confex.com/eco/2012/webprogram/Paper36112.html) (archived copy).
5. Hunt 1993, *Abies bifolia*, [Flora of North America 2](http://www.efloras.org/florataxon.aspx?flora_id=1&taxon_id=233500003) (archived copy).
6. FEIS, [Abies lasiocarpa](https://research.fs.usda.gov/feis/species-reviews/abilas), read through a page summary with quotes.
