# Second check of the five grass tables

Agent `vt-grasses`, 2026-12-25. Checked: `sp-bluebunch` 2534fe00d, `sp-cheatgrass` 88907c7c2, `sp-wildrye` 8ce4fa9a6, `sp-ricegrass-needle` c1263a8b8, `sp-bluegrass-sedges` 7321de64e. Corrections went to `col-herbs` by note at 00:49.

Verdicts: **confirmed** (I opened the source and it says so), **wrong**, **not in source**, **not opened**. Web pages were read through a reader that quotes them; PDFs as text, with the tables and figures named below as page images.

## Wrong, worst first

| # | Where | Now | Should be | Evidence |
|---|---|---|---|---|
| 1 | `ricegrass_needle.rs` `HECO26.cured_share`, `.head`, `HECO_EXTRA.pheno` | 0.10; green head 0.254/0.253/0.133; ripe 9 July, half cured 24 July | 0.45; `HECO_RIPE` 0.42/0.375/0.270; `[72, 147, 160, 177, 191]` | Blaisdell 1958, table 1, Dubois, Idaho: heads out 18 June, ripe 1 July, sheds 4 to 20 July, drying 3 July, dried 1 August. Minus the 22 days `sp-bluebunch` uses |
| 1 | same file, `ACHY.cured_share`, `ACHY_EXTRA.pheno` | 0.20; ripe 25 June, half cured 11 July | 0.38; `[76, 146, 162, 179, 196]` | same table: heads out 17 June, ripe and drying 3 July, dried 6 August |
| 2 | same file, `ACHY.culms` | 26 | 12 | same bulletin, table 9: mean 11.8 a plant, 0 to 27.6, 1933 to 1940. The 26 came from seeds per plant over a guessed 35 seeds per head |
| 3 | `bluebunch.rs` `SANDBERG_EXTRA.stands` | cover 0.07 at 12.6 tufts per m2 | 0.028 by the form's own `cover()`; about 29 tufts per m2 give 0.063 | table's own plot median 6.7 %; Bates and Davies figs. 2 and 3, read by me: 29 per m2 and 6.3 % on bluebunch sites, 18 to 29 per m2 on five of six sagebrush types (3 on needlegrass sites) |
| 4 | `bluegrass_sedges.rs` `CAGE2.head` | 0.19/0.14/0.064, the spike alone | 0.107/0.115/0.044, the mean of stalk and spike | the form's test prints it, then skips this species (`k == 3 \|\|`) |
| 5 | `wildrye.rs` `SPAI.width_m` with `involute: true` | 3 mm | about 1.5 mm | NRCS: "less than four millimeters" is the flat blade; Yavapai: "less than 1/16 inch" |

**Item 1 is a choice between two sources.** Manske (North Dakota, summer rain) has needle-and-thread mature on 22 July and leaves 25 % dry on 11 to 19 August, by site. Idaho sagebrush steppe is a month ahead in curing. I prefer Idaho: same vegetation, and PSSP6 and POSE in the same profile already use that table with that shift. Uncertainty stays at about 10 days.
Items 1 and 2 were tried as a patch: 5 of 5 tests pass after the calendar test's own dates and four far areas were changed (ACHY head 8.06e-4, top 0.0153; HECO26 head 1.25e-3, top 0.0163 m2).

## Confirmed values

| Table | Value | Source opened |
|---|---|---|
| bluebunch | stalk 35.8 cm (14 years), leaf 16.4 cm (16 years), means recomputed | Blaisdell table 8 |
| | stalks per plant 10.5 and POSE 4.0, means recomputed | table 9 |
| | all PSSP6 and POSE dates | table 1; POSE also in FEIS |
| | height 1 to 2.5 ft, blade "commonly 1/16 inch", head to 6 in; POSE to 12 in, blades 1 to 3 in, panicle to 4 in | USU |
| | blade 4 to 6 mm, spike 76 to 200 mm | NRCS guide |
| wildrye | tetraploid race in Utah, "generally non-glaucus with green foliage"; seed heads mid June to mid July; blades 15 to 25 in; 3 to 6 ft, 10 ft at best | NRCS guide, 2012 text |
| | foot 0.6 to 1.2 m, spike 10 to 29 cm, to 2 m tall | FEIS |
| | 105 tillers; 122, 135, 148 g; 540 to 823 g untouched | Perry and Chapman |
| | saltgrass 15 to 45 cm, 2,000 to 3,000 stems per m2, 18 to 99 % cover, dates | FEIS |
| | sacaton 50 to 100 cm, panicle 4 to 16 in, clump 2 ft or more | NRCS, USU, Yavapai |
| ricegrass-needle | ricegrass 25 to 70 cm, blade 0.1 to 1 mm, panicle 9 to 20 by 8 to 14 cm, branch 3 to 15 cm | UVU |
| | plants 28.5 and 78 cm, seeds 35 to 2,457 and 210 to 4,544 | Ezzell poster |
| | needle-and-thread 1 to 3 ft, foot under 4 in, panicle 4 to 8 in, awn 4 to 5 in, glumes 3/4 to 1 in | USU |
| | stalk 45.1 cm, leaves 10 to 30 cm by 1 to 3 mm, North Dakota dates | Manske |
| | 20 and 52 vegetative tillers, about 2 flowering | Am. J. Botany 2017, fig. 1 |
| | stalks per tuft: entry 6 was marked an estimate; it is measured, 6.2 | Blaisdell table 9 |
| sedges | water sedge 770 / 900, 890 / 1,000, 850 / 970, 590 / 640 stems per m2; standing crop curve; green until early September | Briggs figs. 3 and 4 |
| | water sedge 505 per m2, 6 to 9 % flower, 4 to 5 leaves, 4,500 to 11,400 ft | FEIS |
| | heights, widths and spikes of water, beaked, Geyer's sedge, hairgrass, slender wheatgrass; Nebraska sedge "bluish" | Montana Field Guide, USU, FEIS |
| cheatgrass | density, dry dates 5 and 30 June, panicle 5 to 20 cm, the "60 m" misprint | FEIS |
| | sixweeks fescue 3 to 12 in, panicle 1 to 4 in, blade 1 to 2 mm by 2 to 10 cm, under 5 % cover, 0.5 to 10 and 121 to 123 plants per m2, 2 % at Clarkston, "among the most important" early annuals | USU, FEIS |
| | bluebunch sites: 29 Sandberg bluegrass and 8 large bunchgrasses per m2, cover 26, 13 and 6.3 % | Bates and Davies figs. 2 and 3 |

## Smaller points

- Wildrye table leaves out USU's 2 to 5 ft. The mean of 1.7 m is above that and inside NRCS; keep it, but not taller.
- Ricegrass glumes: UVU says 5 to 9 mm, the table 5 to 8. Harmless.
- Beaked sedge starts at 5,700 ft (1,740 m) in USU, 1,830 m in the form's `patch`. Harmless.
- `MOIST_REFL` and `SALINE_REFL` were fitted with the old PSSP6, POSE and HECO26 entries. `col-herbs` computes its own colour and fill, so they must simply stay unused.
- The shader draws at most 128 blades and widens the rest to match. DISP (220 + 8) is drawn 1.8 times too wide near the eye (about 4.5 mm, measured at most 3.5), LECI4 (204 + 51) twice, until wildrye parts are wired. Read in the shader, not seen in a picture.

## Tests

All pass with plain rustc: bluebunch 7, sixweeks fescue 6, ricegrass-needle 5, sedges 6 (pod 4), wildrye 7 (pod 4, 243 s).

| Form | Held to the table | Held only to itself |
|---|---|---|
| bluebunch | feet, stalk counts, heights, PSSP6 cover, cured share | POSE cover is printed, never compared: this hid item 3 |
| sixweeks fescue | sizes, density | crown and patches (estimates) |
| wildrye | tufts, shoots, heights, spikes | cover: near against its own far formula, with old companion species |
| ricegrass-needle | tuft and head sizes, awns | the calendar test holds the form's own dates: this hid item 1. Head area against its own constant |
| sedges | stems, leaf area, widths, spikes, the year | Geyer's head colour skipped: this hid item 4 |

## Sanity

- Greens and straws lie inside the ranges of `measured-optics.md`. Exceptions, both marked as estimates by their authors: Nebraska sedge is bluer (blue over red 0.84) than any measured grass or sedge there; the ripe heads of ricegrass and needlegrass are brighter than all cured grass.
- Cover of every stand is below 1. Dates move 3.3 days per 100 m, so at 3,000 m they fall 52 days after those at 1,400 m.

## Not opened or not checked

- NRCS ecological sites R028AY006UT and R028AY001UT (archive refused, the new host answered 503). The wildrye counts of 0.40 and 0.07 per m2 and the saltgrass share of 60 % rest on them.
- AIM plot numbers and the Idaho quadrat maps (bluebunch heights, foot sizes, tufts per m2): author's own analysis, not repeated.
- Figure 4 of Bates and Davies (5.5 bluebunch per m2); Hulbert 1955 in the Colorado review; Saskatchewan and Wikipedia pages; all photos.
