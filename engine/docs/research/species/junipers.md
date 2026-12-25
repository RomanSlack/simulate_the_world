# Utah juniper and Rocky Mountain juniper: measured numbers

Written 2026-12-25 by `sp-junipers`. Form in code: `layers/trees-conifer/src/forms/junipers.rs`. JUOS = *Juniperus osteosperma*, JUSC2 = *J. scopulorum*. **M** measured (the source gives it), **D** derived (sum shown), **E** estimate (my judgement).

## What the engine draws today (read in the code at 40c8a450f, not rendered)

- No juniper exists. `form_of` gives every "Pinyon" or "Juniper" community the stand form `PINYON_JUNIPER` (stand/src/lib.rs): round crowns, radius 2.0 m, from 1.0 to 5.0 m above the ground, on the 4 m lattice. Pinyon-juniper is 26 km2 (0.97% of the land) in `ecology/data/communities.csv`, 1,535 to 2,202 m.
- The tree map (`map.rs`) leaves these communities out (`pass.rs`, row 7 w = 0), so there is **no real tree up close**. Worse, `needle` is false there, so above 1,650 m they get the "stragglers of the mixed-conifer belt": Douglas fir and white fir, which FIA does not count among the leading trees there (all species that are neither juniper nor pinyon: 5% of stems).
- Leaf colour before the fit to the June albedo is `NEEDLE_R` 0.063 / 0.165 / 0.044 in satellite bands, G/R 2.6. Measured juniper sprays: 0.136 / 0.134 / 0.069, G/R 0.98.
- A juniper as a fifth species was tried and reverted by conifer-a (experiments.jsonl, runs j1 to j3): yellow dots on bare rock domes at vv014. That was rock at Olympus, not the juniper belt. Keep junipers off high rock faces: use `grows_*` below.

## Size (M: FIA; D: width)

FIADB Utah tree table, live trees with a measured height, twelve Wasatch counties (003, 005, 011, 023, 029, 033, 035, 043, 045, 049, 051, 057), inventories since 2000, root collar diameter (DRC) 12.7 cm and more. Percentiles 10 / 50 / 90. Data: [FIA DataMart](https://apps.fs.usda.gov/fia/datamart/), local copy `$STW_DATA/raw/ecology/fia`.

| quantity | JUOS | JUSC2 | |
|---|---|---|---|
| height, m | 2.4 / 3.7 / 5.5 (98%: 7.3) | 3.7 / 6.1 / 9.1 (98%: 10.7) | M |
| root collar diameter, cm (several stems: root of summed squares) | 14.7 / 24.6 / 47.2 | 15.0 / 24.4 / 45.7 | M |
| crown width, m | 2.4 / 3.65 / 5.4 | 2.2 / 3.4 / 5.3 | D |
| crown width over height | 0.63 / 0.98 / 1.59 | 0.37 / 0.56 / 0.87 | D |
| crown radius, h in m | 1.197 h^0.315, x0.70 / x1.44 | 0.699 h^0.495, x0.68 / x1.40 | D |
| mean crown area, m2 | 12.1 | 11.1 | D |
| lowest foliage over height (1 - uncompacted crown ratio) | 0.01 / 0.05 / 0.20 | 0.01 / 0.05 / 0.22 | M |
| stems at the collar: one / two / four and more | 28 / 16 / 44% | 72 / 9 / 14% | M |
| dead share of standing stems, plots since 2009 | 12% | 4% | M |
| crown dieback, % (50 / 90%) | 5 / 10 | 0 / 0 | M |
| smaller trees (2.5 to 12.7 cm): share of stems / of crown area | 35 / 7% | 43 / 7% | M / D |

- Width (D): FVS equation 06602 (Bechtold 2004, model 2; [cwcalc.f](https://github.com/USDAForestService/ForestVegetationSimulator/blob/main/vie/cwcalc.f)) at each tree's own DRC, compacted crown ratio, elevation and position. It is the Rocky Mountain juniper equation; FVS has no Utah juniper one, so JUOS width is a proxy.
- Check on JUOS width (M): 33 felled trees in Nevada, [Miller, Meeuwig and Budy 1981, USDA INT-273](https://archive.org/details/biomassofsinglel273mill), table 1: height 4.2 / 5.1 / 5.0 / 6.7 m with mean crown 2.5 / 3.4 / 4.1 / 6.1 m, so width over height 0.60 / 0.67 / 0.82 / 0.91. At those heights my sample has 0.87 / 0.80 / 0.80 / 0.72: same middle, and big old trees may be wider than drawn here.
- Longest over shortest crown diameter 1.38 / 1.19 / 1.25 / 1.24 (D, same table).
- Diameter at breast height over DRC 0.48 / 0.55 / 0.50 / 0.55 for JUOS (D, same table), hence `dbh_over_h` 0.034 (D). JUSC2 0.032 (E).

## Outline

| | JUOS | JUSC2 |
|---|---|---|
| z^a (1 - z)^b | 0.18, 0.35 | 0.20, 0.66 |
| radius at 0.1 / 0.25 / 0.5 / 0.75 / 0.9 of the crown | 0.89 / 0.99 / 0.97 / 0.82 / 0.62 | 0.94 / 1.0 / 0.88 / 0.60 / 0.34 |
| basis | widths read by eye off a grid on 4 whole trees, iNaturalist 198972006, 132598802, 345834400, 200874516; rms error 0.07 (E) | one cropped tree, 417146704 (E) |

A juniper in the engine needs its own `tip_slope`: today's 0.4 m per m would cut a 3.7 m Utah juniper to 0.74 m radius at half height (photos: 1.75). JUOS 3.0, JUSC2 1.2 (D from the outline 0.3 to 0.4 m under the top).

## Foliage and bark

| quantity | value | | source |
|---|---|---|---|
| foliage dry mass over crown area, JUOS | 2.4 / 2.7 / 2.9 / 3.1 kg/m2 by size | D | Miller 1981, tables 1 and 3 (biomass x foliage share / ellipse of max and min diameter) |
| projected leaf area per mass | 2.04 m2/kg | M, *J. monosperma*, Arizona | [Grier et al. 1992](https://research.fs.usda.gov/download/treesearch/4559.pdf), table 3 |
| projected leaf area over crown area | 4.9 to 6.4, used 5.6 | D | product of the two; JUSC2 takes the same (E) |
| scale leaf, JUOS | 1.5 to 3.5 x 1 to 2.5 mm | M | [Gymnosperm Database](https://conifers.org/cu/Juniperus_osteosperma.php) |
| last twigs, JUOS | up to 3 cm long, 2.5 mm thick; used 20 x 1.8 mm | M / E | same |
| scale leaf, JUSC2 | 1 to 3 mm; twig at most 2/3 as wide as a scale is long: about 1.1 mm (D) | M | [Gymnosperm Database](https://conifers.org/cu/Juniperus_scopulorum.php) |
| twiglets per m of twig | 250, 300 | E | photographs |
| foliage | JUOS "primarily clumped near ends of branches", pale or yellow-green with whitish wax; JUSC2 branchlets "erect to flaccid", light to dark green, "plants vary greatly in degree of glaucousness" | M | Gymnosperm Database |
| habit, JUSC2 | central trunk, conical crown, branches to the ground, small branches often droop slightly | M | [Silvics](https://research.fs.usda.gov/silvics/rocky-mountain-juniper) |
| dead wood in the crown, JUOS | 2 / 3 / 6 / 7% of the mass by size | M | Miller 1981, table 3 |
| dead limbs per tree | JUOS 1 to 4, 3 more on thick stems; JUSC2 0 to 2 | E | photographs |
| berries | JUOS 7 to 13 x 6 to 12 mm, light brown under strong white-blue wax; JUSC2 6 to 9 mm, blue-black under blue wax | M | Gymnosperm Database |
| bark | JUOS fibrous, long strips, red-brown weathering to pale grey; JUSC2 brown, thin strips | M | Gymnosperm Database |

## Colour (linear Rec.709)

| | value | |
|---|---|---|
| JUOS leaf without gloss | 0.116 / 0.114 / 0.049 | M less 0.02: `needle_juniper`, one sample, species not stated in our table |
| JUSC2 leaf, green to blue-grey plants | 0.089 / 0.099 / 0.040 to 0.084 / 0.098 / 0.080 | D: mean of `needle_juniper` and `needle_engelmann`; blue end x blue spruce over Engelmann spruce (0.95 / 0.99 / 1.66); less 0.02. No JUSC2 spectrum found |
| transmittance | 0.010 / 0.015 / 0 | E: thick scale twigs are nearly opaque; not found |
| brightness from plant to plant | x0.85 to 1.15 | E |
| bark JUOS, JUSC2 | 0.20 / 0.17 / 0.14, 0.15 / 0.11 / 0.085 | E; nearest measured: `wood_weathered_grey` 0.142 / 0.105 / 0.074 |
| crown from far, `crown_rgb` | JUOS 0.034 / 0.035 / 0.013 | D: two-stream; `canopy_oak_scrub` measures 0.046 / 0.041 / 0.017 |

## Where and how far apart

- Canopy cover of pinyon-juniper plots, same counties: 12 / 25 / 45% (M). Live trees over 12.7 cm: 74 / 223 / 491 per ha (M), so 6.7 m from tree to tree at the median (D). Two independent numbers agree: 25% cover with the crowns above needs 216 trees per ha in the test.
- Stems in pinyon-juniper forest types (M): JUOS 76%, singleleaf pinyon 13%, JUSC2 5%, Colorado pinyon 2%, others 5%. The map has no room for a pinyon, so `WOODLAND` shares all of it between the junipers. The missing pinyon is a known error of about one tree in seven.
- On the Wasatch side (counties 011, 035, 049, 057, longitude above -112) JUSC2 is 53% and JUOS 37% of these trees on 27 plots; in Salt Lake and Tooele counties JUOS is 86% (M).

Per mille of all conifer stems over 12.7 cm (M, plots since 2000):

| m | JUOS, 12 counties | JUOS, Oquirrh and Wasatch | JUSC2, 12 counties | JUSC2, Oquirrh and Wasatch |
|---|---|---|---|---|
| 1,650 to 1,800 | 888 | 667 (4 plots) | 7 | 0 |
| 1,800 to 1,950 | 759 | 531 | 43 | 47 |
| 1,950 to 2,100 | 714 | 495 | 37 | 95 |
| 2,100 to 2,250 | 289 | 210 | 131 | 63 |
| 2,250 to 2,400 | 47 | 0 | 89 | 81 |
| 2,400 to 2,550 | 13 | 0 | 59 | 4 |
| 2,550 to 2,700 | 0 | 0 | 14 | 0 |

By aspect at 2,100 to 2,250 m, north / east and west / south: JUOS 20 / 354 / 512, JUSC2 68 / 12 / 289. By slope at 1,800 to 2,400 m, JUOS falls from 545 at 18 to 30 degrees to 230 above 30. `grows_utah` and `grows_rocky` are drawn through these by hand, weighted to the Oquirrh and Wasatch columns (D). Effect of ridges: not found, left out. JUSC2 x1.5 on rock: E ([FEIS](https://research.fs.usda.gov/feis/species-reviews/junsco): frequent fire "often restricted junipers to rocky sites").

FIA plots lie on forest land only: lone junipers in sagebrush and in the city's foothill edge are under-sampled.

## Wiring

1. `near.rs` `CONIFERS`, `shoots.rs` `habit` and `specs`: `KIND_ROCKY` (6) and `KIND_UTAH` (7). `TIP_SLOPE` per kind, here and in `spires.slang`.
2. `pass.rs`, row 7 w: drop `&& f.name != crate::PINYON_JUNIPER.name`, so that the tree map draws these communities and the stand stops drawing its round crowns there.
3. `map.rs` `tree`, before the band logic: in a pinyon-juniper community place by cover alone, not by `june * smoothstep(1_750.0, 2_450.0, ..)`, which removes nearly all trees at this height, and not in bands:
   `let which = if unit(h2[1]) * 1000.0 < WOODLAND[0] as f32 { Which::Utah } else { Which::Rocky };`
   `if !stands(which, h[2], cover_permille, cell_dm2) { return None; }` with the community's cover (measured median 250) and the cell's area (4.5 m: 2025).
   Then `let p = plant(which, [ci, cj, face as u32], seed);` gives `height_m` and `radius_m = (p.radii[0] * p.radii[1]).sqrt()`.
4. Elsewhere on conifer ground: `grows_utah(..)`, then `grows_rocky(..)`, against one hash modulo 1000, before today's species choice.
5. Stand form for the far view, if it stays: `PINYON_JUNIPER: Form { r: 1.96, b: 1.99, hc: 2.19, .. }` (area-mean height 4.18 m, foliage from 5% of it; now 5.0 m and 1.0 m).
6. Several stems: `shoots.rs` `grow` knows one. `forms::junipers::grow(&plant)` returns `stems`, `limbs`, `dead` (points and radii, the same as `Bark`) and `tufts`. For each tuft, `cut` twigs of 6 cm inside its radius along `axis` until the leaf area reaches `leaf_m2`; dead limbs are `Kind::Dead`. Why not trees-broadleaf's `crown.rs`: its colonised crown suits the wood, but its leaves are blades and it has no needle or scale twigs; the shoots pass already has both.
7. Archetype heights: Utah 2.5, 4, 6.5 m is right. Rocky is taller: 3, 6, 9 m.

## Tests

`rustc --edition 2024 -O --test layers/trees-conifer/src/forms/junipers.rs`: 7 tests, 1.7 s, all pass on pod 3. Sizes at 10, 50 and 90% within 8% of the table over 20,000 plants; stem counts within 3% (single) and 8% (mean); collar sections add up; tufts inside the outline (under 1% stray) over 1,000 plants; leaf colour, cover from above and crown area against the far numbers within 3%; cover 12 to 40% within 8% on a 4.5 m lattice; elevation and aspect. `TOP_FILL` (0.84, 0.926) is what this form gives, not a field measurement. The spacing and cover tests were seen failing before their constants were fitted.
