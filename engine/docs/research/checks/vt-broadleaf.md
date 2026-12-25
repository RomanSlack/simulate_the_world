# Second check: six broadleaf tables

2026-12-25, `vt-broadleaf`. Branches read: `sp-bigtooth-maple` edb332e4, `sp-box-elder` fa502940, `sp-fremont-cottonwood` 0f572c5b, `sp-narrowleaf-cottonwood` 4f5cefb9, `sp-peachleaf-willow` e7a33bff, `sp-birch-alder` 904633ee. Engine: `col-trees` 1da0bba7.

**Confirmed**: the source was opened again, or the number computed again from the raw table, and agrees. FIA (Utah tree and plot tables) and the USGS cottonwood list were computed again on the pod with new scripts; for maple the lane's own script was run again. Web pages were read through a reader that quotes them, not by eye.

## Result

No number typed over wrongly, and none of the values wired by the collector is plainly wrong. The faults are in what surrounds the numbers:

1. **Peachleaf willow has no upper limit in the engine.** [FEIS](https://research.fs.usda.gov/feis/species-reviews/salamy), which the lane could not open: Utah 3,510 to 5,610 ft (1,070 to 1,710 m). `place.rs` plants it beside creeks at any height (`UNDER` 140 per mille, `RIPARIAN` 200).
2. **Height datum.** `narrowleaf_per_mille` takes metres above sea level; `place.rs:402` gives it `ground.height`, which is ellipsoidal (`place.rs:239`), 16 m lower here by the birch lane's figure. Up to 6% of the cottonwoods between 1,400 and 1,500 m come out as the wrong species.
3. **`fremont_cottonwood::mean_colour` is not a crown colour.** It mixes single leaves with dead wood (old trees .099 / .117 / .058) and leaves out the shade between leaves. Measured whole canopies: .039 / .042 / .022 (aspen) to .070 / .069 / .039 (sedge and willow). As a far crown it would be 1.4 to 2.8 times too bright. `narrowleaf_cottonwood::mean_leaf` is named rightly but has the same limit. Neither is wired.
4. **Alder stems in `clump()`** reach 18 cm on a 7.6 m clump. [FEIS](https://research.fs.usda.gov/feis/species-reviews/alninc): "usually less than 4 inches (10 cm)". The form's test holds alder to birch's 20 cm. Alder is not wired yet.
5. **The forms' tests do not hold most entry fields.** 13 wrong values tried, 9 passed (list below).

## Values checked

| Species | Value in table and form | Source, opened again | Verdict |
|---|---|---|---|
| Maple | canopy height 4.0 / 7.7 / 10.9 m; stems over canopy .27 / .36 / .52 / .74 / .93 | FIA, lane's script | confirmed |
| | trunks per collar 57 / 19 / 8 / 5 / 11%; collar over height .018 / .026; 3,900 stems per ha; LAI 3.9; cover 27 / 59 / 85%; crown base by height; aspect and site classes; elevation | same run | confirmed |
| | to 15 m, 8 m as a shrub; leaves 2.5 to 10 cm wide; 1,680 layered stems per acre; Utah 4,200 to 9,200 ft; 1 June, 25 September, 3 October | FEIS | confirmed. FEIS says "senescent" on 25 September and "fallen" on 3 October, no word on colour |
| | blade 5 to 9 cm; 5 to 12.7 cm; 4 to 12 x 4 to 14 cm; stalk 2.5 to 5 cm | Virginia Tech, USU, Trees and Shrubs Online | confirmed |
| | blade used 7.5 cm | USU range plants, cited but not for this: leaves "about 4 inches" across, trees average 35 ft | left out by the table; with it the mean is 8.0 cm. Small |
| | leaf area over trunk section 2,160 +- 199 | von Allmen 2015 | confirmed |
| | leaf, bark colours | measured-optics.md | confirmed, .02 of gloss taken off once |
| Box elder | 12 to 15 m, to 21 m; 3 to 7 leaflets; leaf 15 to 38 cm; Utah 1,219 to 3,048 m; seeds ripe September and October, shed to March | FEIS | confirmed |
| | seed dates also cited to Silvics | Silvics | says ripe **August** to October, and 15 to 23 m tall. The form's ramp (tan by 25 September) fits both |
| | FIA 2.7 / 9.1 / 14.9 m, 32 trees | recomputed | confirmed |
| | 13 to 20 cm leaf, leaflets 5 to 10 x 3 to 6 cm, seed 2.5 to 4 cm | USDA guide | confirmed |
| | leaflets 4 to 13.5 x 3 to 8 cm, stalk 4.5 to 10.5 cm, 15 to 50 flowers; western form 3 to 5 leaflets | Trees and Shrubs Online | confirmed; it gives the 3 to 5 under var. *texanum*, with *interius* as a synonym |
| | 10 to 15 m by 7 to 10 m; 45 ft and 24 in | KPU, USU | confirmed |
| | males over females .65 streamside, 1.62 dry | Dawson and Ehleringer 1993, abstract | confirmed |
| | 77% and 41% of transpiration | Hultine 2007, abstract (31 + 46, 20 + 21) | confirmed |
| | seed production "measured, Red Butte" | Hultine 2008, abstract | May to June confirmed; the abstract as read does not name Red Butte |
| Fremont | height 14.0 / 16.6 / 20.2 m, trunk over height .041 / .056 / .079, 63 trees over 60 cm; live crown by age | USGS P136LUQB, the lane's copy of the CSV | confirmed. The release's page says "cottonwood", not which species |
| | FIA heights, largest 32.6 m, six trunk classes | recomputed | confirmed |
| | to 25 m; blade 4 to 10 x 4.5 to 12.5 cm; 760 to 1,860 m | UVU | confirmed |
| | blade used 7 cm | USU tree browser, cited only for bark and autumn: 3 to 6 in long, 4 to 5 in wide, stalk apart | **the table leaves out this disagreement.** The engine's old .085 lies in both ranges |
| | basal area 13.2 to 28.9 m2/ha, trunks 11.7 to 58.4 cm, 1,803 trees; LAI 3.5, k 1.25 | abstracts | confirmed |
| | turn on day 285 | FEIS, new here: leaves age in late September, fall in mid October, no place named | fits |
| Narrowleaf | height from 30 cm 13.8 / 18.6 / 22.6 m (68 trees) | recomputed: 13.4 / 18.3 / 22.6 (71 trees); north of 39.8 N 15.2 / 17.7 / 22.3 (43) | confirmed. Books stop at 20 m, so the top of the range rests on FIA alone |
| | trunk over height .020 / .026 / .034; crown ratio 65% | recomputed (uncompacted ratio) | confirmed |
| | blade 5 to 9 (13) x 1 to 2.5 cm, stalk under 15 mm, "dull yellow", 15 to 20 m | USDA guide | confirmed |
| | 2 to 4 in, shallow furrows; 2 to 5 in, deep furrows, 60 ft | USU, Virginia Tech | confirmed, and they do disagree on the bark as the table says |
| | 6.7 trunks, 9.2 m, up to 53 | Gom and Rood 1999, abstract through a search result | confirmed; 53 is the most of all species in the grove |
| | 60, 69, 86, 84% clonal; 200 to 300 m; 25 to 30 year floods | Roberts 1999, abstract | confirmed |
| | 1,500 to 1,800 m north, to 2,450 m south; sprouts to 50 m | FEIS | confirmed |
| Willow | 3 to 20 m, 1 to 4 leaning trunks to 0.4 m, blade 5 to 10 (15) x 1 to 3.5 cm, stalk 6 to 20 mm, twig colour | NYBG | confirmed |
| | Utah tree 33 ft high, 52 ft wide; Idaho 42 and 40, champion 50 and 64 | both registers | confirmed |
| | 5 to 8 m by 5 m; 0.15 to 1.0 m a year | Alberta | confirmed |
| | 6 to 11 m | FEIS, new here: to 12 m, "often leaning" | fits |
| | 5.5 to 13 cm, single trunk | British Columbia | confirmed. It also gives 2.5 to 4 cm of width, broader than the .24 used |
| Birch | under 20 ft, stems under 8 in, 4,000 to 8,800 ft; 30 to 40 ft at times; 1 to 2 in leaves, catkin 1 to 1 1/4 in | USU, two pages | confirmed |
| | 12 to 22 stems | FEIS, new here: "massive clump" of 100 or more is possible; under 10 m | fits, photos not opened again |
| | blade 40 to 50 (75) x 25 to 45 mm | Trees and Shrubs Online | confirmed |
| Alder | 15 to 25 ft, 20 to 95% cover | Colorado report | confirmed |
| | 15 to 25 ft high and wide; to 40 ft; leaves 2 to 4 in, cones 1/3 to 1/2 in; "Fall Color: No" | USU, Virginia Tech | confirmed |
| | stem size "not found" | FEIS: under 10 cm; 4.6 to 12 m; Utah 4,100 to 9,005 ft | now found |

## Not opened or not repeated

FEIS and NRCS pages that a lane could not read were open to us; this list is what stayed shut. NDSU, Iowa State, Wildflower Center, the Red Butte flora (Ehleringer 1992, access denied), the Gunnison report, GTR-253, the USDA alder guide: not opened. CABO birch and alder spectra: not converted again, and measured-optics.md has no row for either, so those two leaf colours rest on the lane alone. All iNaturalist photo readings (birch stem counts, willow lean and hanging leaves, autumn dates, the narrowleaf records by elevation): not repeated.

## Tests

On pod 4 with rustc 1.92: maple 6, box elder 8, Fremont 8, narrowleaf 8, willow 8, birch and alder 9, all pass. Maple ran with its `use` line pointed at `kind.rs`.

They hold the generated trees well: counts, leans, spacing and elevation splits compare with numbers from the tables. They hold the entry fields badly. Wrong values tried:

| Caught | Not caught |
|---|---|
| narrowleaf height 10 to 17 and 12 to 25; willow height 9 to 20; Fremont crown width .60 | box elder height 7 to 20, crown width .46, trunk .054, leaf red .160; narrowleaf trunk .052; willow crown base .40; birch crown width .62, leaf red .137; Fremont leaf red .167 |

`forms_match` in `species.rs` compares the engine with the forms, so a slip in a form passes both. The test below holds five fields of all six to the measured ranges; it goes beside `forms_match`, with the macro before it:

```rust
    macro_rules! of {
        ($e:expr) => {{
            let e = &$e;
            [0.5 * (e.height_m.0 + e.height_m.1), e.crown_w_over_h, e.crown_base, e.dbh_over_h, e.leaf_refl[1] + 0.02]
        }};
    }

    /// Entries inside what sources opened twice say (docs/research/checks/vt-broadleaf.md):
    /// mean height (m), crown width over height, crown base, all trunks' diameter over height,
    /// green reflectance of a leaf with its gloss (measured-optics.md, 10 to 90%).
    #[test]
    fn entries_are_in_the_measured_ranges() {
        use crate::forms::*;
        type R = (f32, f32);
        let rows: [(&dyn Fn() -> [f32; 5], [R; 5]); 6] = [
            (&|| of!(fremont_cottonwood::ENTRY), [(14.0, 20.2), (0.55, 1.09), (0.12, 0.40), (0.041, 0.079), (0.096, 0.157)]),
            (&|| of!(narrowleaf_cottonwood::ENTRY), [(13.4, 20.0), (0.39, 0.77), (0.13, 0.60), (0.020, 0.035), (0.075, 0.088)]),
            (&|| of!(box_elder::ENTRY), [(7.7, 11.5), (0.68, 1.03), (0.20, 0.58), (0.018, 0.034), (0.096, 0.124)]),
            (&|| of!(peachleaf_willow::ENTRY), [(5.0, 12.0), (0.75, 1.58), (0.00, 0.30), (0.030, 0.045), (0.107, 0.129)]),
            (&|| of!(bigtooth_maple::BIGTOOTH_MAPLE), [(4.0, 10.9), (0.33, 0.78), (0.10, 0.50), (0.018, 0.026), (0.073, 0.129)]),
            (&|| of!(birch_alder::WATER_BIRCH), [(3.0, 6.1), (0.60, 1.20), (0.00, 0.30), (0.022, 0.045), (0.073, 0.092)]),
        ];
        for (i, (v, r)) in rows.iter().enumerate() {
            for (k, (x, (lo, hi))) in v().iter().zip(r).enumerate() {
                assert!((lo..=hi).contains(&x), "species {i}, value {k}: {x} not in {lo}..{hi}");
            }
        }
    }
```

Run on pod 4: passes on the six entries as they are, fails with the wrong box elder height, width and trunk, narrowleaf trunk and willow crown base from the list above. It still lets birch width .62 pass, since two of the four photographed clumps are that narrow (.6). The colour cases were not run. Not run inside the crate. Not every range is a measurement: crown base of Fremont and willow and the crown widths of Fremont, willow and birch come from photos and guides, the willow's trunk and the birch's upper trunk limit are judgement.
