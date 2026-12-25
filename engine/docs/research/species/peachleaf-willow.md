# Peachleaf willow (Salix amygdaloides, SAAM2)

Species agent `sp-peachleaf-willow`, 2026-12-25. Code: `layers/trees-broadleaf/src/forms/peachleaf_willow.rs`.
Compared with `PEACHLEAF_WILLOW` on `swarm/valley-trees-with-aspen` (9aa8fb7c), the same row as on the swarm tip.

**measured**: a source gives it. **photo**: read by eye from dated, located iNaturalist records (evaluation only, never read by
the engine; angles about plus or minus 10 degrees; people photograph remarkable trees, so spread and lean are biased upward).
**derived**: computed from those. **estimate**: judgement.

## What is wrong today, biggest visible error first

1. **Leaves do not hang.** In `crown.rs` a blade points on average 65 degrees away from straight down (port of the formula, on a
   level shoot). In the photos the leaves of a level shoot hang in a row 10 to 25 degrees from straight down, on looping stalks, and
   show their pale undersides. This is the curtain look of the tree. A pull of (1.4, 3.0) in place of (0.1, 0.9) gives 19 degrees.
2. **Too narrow and too regular.** The engine's trees are 0.70 to 0.95 as wide as high. Seven measured or photographed trees run
   from 0.75 to 1.84, median 1.03. The largest one on the Jordan River is 1.6 times as wide as high.
3. **Never one trunk.** The engine draws 2 to 4; sources say 1 to 4. Trunks lean as a clump and curve up again; the engine
   splays them evenly around the foot, so a clump never leans one way.
4. **Twigs in trunk bark colour** (grey-brown); real ones are golden to red-brown.
5. **Underside not pale enough**, by both-sided photos and by the one measured pale underside we have (aspen).

## Form

| Quantity | Engine | Value | Kind | Source |
|---|---|---|---|---|
| Height, whole range | 6 to 11 m | 3 to 20 m | measured | [NYBG][nybg] (Gleason and Cronquist 1991) |
| Height, plains and shelterbelt | | 5 to 8 m; 5.2 to 7.9 m | measured | [Alberta][ab]; [Iowa State][ia] |
| Height, largest listed in Utah | | 10.1 m (33 ft, 2019) | measured | [Utah big trees][ut] |
| Height, Idaho record; US champion | | 12.8 m (42 ft); 15.2 m (50 ft) | measured | [Idaho register 2019][id] |
| Height used | 6 to 11 m | **6 to 11 m, unchanged** | estimate | inside all of the above; the 6 to 12 m of the brief also fits |
| Crown width over height, measured trees | 0.85 | Utah 1.58 (52 ft); Idaho 0.95 (40 ft); champion 1.28 (64 ft) | derived | same registers; Idaho prints spread / 4 |
| same, from photos | | 0.75, 0.88 (cut by the frame), 1.03, 1.84 | photo | records 364939318, 364903585, 32124459, 19692023 |
| same, guides | | 0.77 (5 m at 5 to 8 m); 0.5 (Minnesota, 15 to 21 m tall) | derived | [Alberta][ab]; [UMN][umn] |
| Crown width over height used | 0.85 | **1.0**; per tree 0.70 to 1.16, one in 12 sprawls at 1.35 to 1.85 | estimate | between median 1.03 and guide 0.77; the sprawl share is a guess |
| Crown base over height | 0.20 | **0.12** | photo | foliage reaches the ground or water in about half of 10 whole trees, 0.15 to 0.3 in the rest |
| Trunks | 2 to 4 | **1 to 4** | measured | [NYBG][nybg] "1-4 often leaning trunks"; [MN DNR][mn] "one or multiple" |
| Share with 1, 2, 3, 4 trunks | even | 35, 30, 20, 15% | estimate | BC: ["usually with a single trunk"][bc] |
| Trunk lean from vertical | 11 to 27 (several), 1 to 12 (one) | 5, 5, 5, 15, 20, 23, 25, 35, 35, 40, 45, 50, 65 degrees; median 25 | photo | 13 trunks |
| Lean toward water | none | two trees in three | estimate | one tree over a pond in the photos |
| Trunk diameter, all trunks, over height | 0.035 | **0.035, unchanged** | estimate | registers: 0.045 (Idaho), 0.058 (champion), 0.092 (Utah), all record trees |
| Largest trunk | | 0.4 m; 0.6 m | measured | [NYBG][nybg]; [MN DNR][mn] |
| FIA trunk sizes in Utah | | not found: 0 trees of species code 920 to 929 in `UT_TREE.zip` | measured | FIA DataMart; plots miss narrow stream banks |
| Crown leaf area index | 3.6 | not found; unchanged | estimate | |
| Branches | droop 0.06 | "slightly weeping, spreading"; "weeping" | measured | [UMN][umn]; [MN DNR][mn] |

## Twigs, leaves, bark

| Quantity | Engine | Value | Kind | Source |
|---|---|---|---|---|
| Growth in a year, taken as shoot length | 0.26 to 0.53 m | 0.15 to 1.0 m | measured | [Alberta][ab] (tree growth, not shoots as such) |
| Leaf spacing on the shoot | bunches of 3 to 5 | one about every 2 cm, in a row | photo | record 387301450 (Utah), about 20 leaves on 30 cm |
| Blade length | 10.5 cm | 5 to 10 (15); 5 to 12; 5 to 13; 5.5 to 13; 14 cm | measured | [NYBG][nybg]; [Alberta][ab]; [USU][usu]; [BC][bc]; [MN DNR][mn] |
| Blade length used | 10.5 cm | **9 cm** | derived | median of the five midpoints, 8.9 cm |
| Width over length | 0.24 | **0.24, unchanged** (0.17 to 0.33; two Utah leaves 0.19, 0.25) | measured, photo | [NYBG][nybg]; record 101716482 |
| Stalk | | 6 to 20 mm, often twisted | measured | [NYBG][nybg] |
| Leaf reflectance, upper, less 0.02 gloss | 0.071 / 0.098 / 0.026 | **0.075 / 0.098 / 0.030** | measured | `leaf_willow`, [measured-optics](../measured-optics.md) (*S. interior, alba*; not this species) |
| Leaf transmittance | 0.064 / 0.085 / 0.000 | **0.062 / 0.087 / 0.000** | measured | same |
| Leaf reflectance, underside | 0.185 / 0.210 / 0.175 | **0.230 / 0.255 / 0.190** | estimate | under over upper in red and green: 1.6 / 1.3, 3.7 / 3.1, 4.7 / 2.7 in three uncalibrated photos (engine 2.6 / 2.1); aspen underside measured 0.230 / 0.260 / 0.149 |
| Twig colour | bark + 0.04 | golden 0.30 / 0.17 / 0.06 to red-brown 0.16 / 0.08 / 0.045 | estimate | "yellowish to reddish-brown" ([NYBG][nybg]); no spectrum found |
| Bark | 0.135 / 0.110 / 0.088, furrow 0.8 | unchanged | estimate | inside the measured fir, pine and oak barks; no willow bark spectrum found. "Deep, broad furrows" ([MN DNR][mn]), "shallowly furrowed" ([BC][bc]) |

## Season

| Quantity | Value | Kind | Source |
|---|---|---|---|
| First records in leaf, 40 to 41 N, 1,500 to 1,800 m | 12 to 25 April, with the catkins | photo | iNaturalist leaf annotations, 37 to 45 N, 100 to 120 W (39 green, 3 coloured) |
| Coloured leaves, same box | 12 October (Utah), 28 October, 2 November | photo | same; green records run to 12 November |
| Seen in photos | half turned 14 October, yellow 19 to 24 October, mostly bare with a yellow top 4 November | photo | records 321167304, 200156163, 322825461, 141705440 |
| Turn day against `AUT_VALLEY` (day 285 at 1,300 m) | about 9 days later | estimate | few records; the bias of who photographs what is unknown |
| Autumn colour | clear yellow, through yellow-green | photo | same records |

The guides disagree with a showy autumn: "insignificant fall color" ([Wildflower Center][wf]), "green leaves remain late into fall"
([Alberta][ab]), fall colour "No" ([USU][usu]). The photos show yellow, late and uneven within a crown. The autumn lane's valley leaf
colours (0.44 to 0.47 / 0.31 to 0.385 / 0.022 to 0.030) fit them; "pale yellow" is not supported. In winter the crowns read as a tan-gold
haze at most, not the bright yellow of planted golden willow (*S. alba*).

## Not found

Shoot length as such, leaf angles and leaf area index in print; crown allometry; bark and twig spectra; Utah stand data. FEIS, Flora of
North America, USGS NVCS and NRCS pages refused the reader, so nothing here is taken from them. The registers print no units: inches and feet
are read from their point totals (girth + height + spread / 4), which add up.

## Wiring (for col-trees)

1. `species.rs`: copy `ENTRY` over index 3 (`PEACHLEAF_WILLOW`).
2. `crown.rs`, in the `let blade =` line, replace `rng.range(0.1, 0.9)` with `rng.range(pull.0, pull.1)`, and before the loops:
   `let pull = if sp.symbol == "SAAM2" { crate::forms::peachleaf_willow::BLADE_PULL } else { (0.1, 0.9) };`
3. `crown.rs`, stems: `form(Address { x: variant as i32, y: 0, seed: crate::LAYER_ID as u32 }, None)` gives count, azimuth, lean and
   diameter of each trunk. Use `d = (Vec3::Z + side * lean_deg.to_radians().tan()).normalize()` at the foot; the `+ Vec3::Z * 0.05` per step there
   already bends it up. Shift the crown centre `c` by the mean of `stem_at(i, 0.5 * h)`, or the crown stays over the foot.
   `crown_w_m / height_m` replaces `crown_w_over_h * rng.range(0.82, 1.12)`.
4. Twigs: in `leaves.slang` the `i.twig != 0u` branch uses `s.bark.rgb + 0.04`; for species 3 use `TWIG_GOLD` to `TWIG_BROWN` by the tree's hash.
5. Placement and far cover: `ENTRY.mean_crown_area()` equals the mean of the individual trees within 3% (tested).

Cost: at the same leaf area index, wider crowns (x1.38 area) and shorter blades (x1.36 count) give about **1.9 times the leaf records** per
archetype. Keeping `blade_m` at 0.105, still inside the measured range, holds it to 1.4 times.

## Tests

`rustc --edition 2024 -O --test layers/trees-broadleaf/src/forms/peachleaf_willow.rs`: 8 tests. Seen to fail with today's width (0.85), with
trunks that do not lean, and with today's blade pull. They test the form file only: nothing here was built into the engine or rendered.

[nybg]: https://sweetgum.nybg.org/science/world-flora/monographs-details/?irn=6257
[ab]: https://www1.agric.gov.ab.ca/$department/deptdocs.nsf/all/agdex1003
[ia]: https://naturalresources.extension.iastate.edu/forestry/iowa_trees/trees/peachleaf_willow.html
[ut]: https://utahurbanforest.org/amazing-trees/big-tree-directory/peachleaf-willow-south-jordan
[id]: https://sites.stat.washington.edu/jaw/CAW/june-2019-id-registry-big-trees.pdf
[umn]: https://trees.umn.edu/peachleaf-willow-salix-amygdaloides
[mn]: https://www.dnr.state.mn.us/trees/peach-leafed-willow.html
[bc]: https://www.env.gov.bc.ca/okanagan/documents/Plant_SAR_Fact_Sheets/Salix_amygdaloides.pdf
[usu]: https://extension.usu.edu/treebrowser/catalog/willow-peachleaf
[wf]: https://www.wildflower.org/plants/result.php?id_plant=SAAM2
