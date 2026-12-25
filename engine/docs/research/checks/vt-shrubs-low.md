# Second check: big sagebrush, rabbitbrush and bitterbrush, elderberry and sumac, rose and Oregon grape, coyote willow and dogwood

Agent `vt-shrubs-low`, 2026-12-25, for the collectors. Tables: `docs/research/species/<name>.md` on the `swarm/sp-*` branches (0878b7411, 15629b917, cbba7b010, 45e856623, bc5001aea). Nothing rendered.

**Result.** The tables copy their sources well: no wrong number or species in what I could open. The faults are in the collector's hand-typed entries for willow and dogwood (`shrubs/src/table.rs`, col-shrubs c9d2626db), plus two estimates that their own source, or another cited one, speaks against. FEIS opened for me tonight, although four of the lanes were refused; its numbers are used below as an independent second source.

## To correct (sent to col-shrubs, 00:44 and 00:48)

| Where | Now | Should be | Why |
|---|---|---|---|
| `REDOSIER_DOGWOOD.refl` | 0.071 0.106 0.019 | 0.091 0.126 0.039 | The tree layer's form takes 0.02 gloss off because its shader adds it back (`species.rs`: "the reflectance less 0.02 of cuticle gloss"). `ShrubKind` holds raw leaves (collector's rule), as all other kinds do |
| `COYOTE_WILLOW.refl` | 0.084 0.109 0.051 | 0.104 0.129 0.071 | same |
| `REDOSIER_DOGWOOD.bark` | 0.130 0.085 0.045 (summer) | 0.190 0.057 0.060 (winter) | One bark per kind, seen when leafless. USU: "Dark, blood-red"; red in winter |
| `REDOSIER_DOGWOOD.stem_r` | 0.0043, from willow | 0.0026 | A radius: 16 mm thick at 1.9 m; thickest measured stem 9.55 mm on 2 m shrubs |
| `REDOSIER_DOGWOOD` stems, lobes | 9; 12, 0.32, 1.3 from willow | 11; 10, 0.38, 0.7 | The form has 18 to 34 stems (the pass draws 11 at most); willow's upright masses do not suit a low dome (lobes: estimate) |
| `COYOTE_WILLOW.stems` | 11 on 1.6 m2 = 6.9 per m2 | 7 | Table: 2.7 to 5.8 measured, form 4.2 |
| `RABBITBRUSH.refl` | 0.242 0.246 0.186 | about 0.203 0.213 0.140 (estimate) | "Stems white-pannose when grown on phases of saline substrates, otherwise stems grayish to green tomentose" (UVU, cited by the table, which says white-felted) |
| Elderberry `autumn` | 0.40 0.33 0.05 | weaker, about 0.20 0.20 0.045 (estimate) | USU tree browser, blue elderberry: fall color "No" |

Smaller, for the tables: rabbitbrush leaves are up to 70 mm by 3 mm for the species, 0.5 to 1.5 mm for the local variety (used correctly). SDSU gives Oregon grape 5 to 9 leaflets, the table cites it only for their size. FEIS gives its stems 10 to 30 cm, so a mean of 17 cm is on the low side but inside. Mountain sagebrush: Rosentreter has flowering from July, used as day 200; FEIS says "usually flower in late summer and fall, but some may flower as early as July", so day 200 is the early end.

## Values opened again

**C** confirmed at the cited source; **C2** cited source not opened by me, but another source agrees; **N** the page I read did not show it; **X** could not open.

| Subject | Value | Verdict |
|---|---|---|
| Sagebrush | persistent leaf 8.3, 17.3, 12.0 mm; length over width 3.1, 5.6, 4.0; stalk 10.4, 20.1, 21.4 cm; shoot 4.7, 11.2, 6.9 cm; heads 82, 150, 80; head width 1.1, 1.2, 1.2 mm | C, means only. The spreads are garbled in the text layer; I did not look at the page image |
| | heights: Wyoming 45 to 100 cm, basin 120 to 180, some 240 and more | C (Idaho bulletin 19). Basin 1 to 3 m: C (Goodrich) |
| | five Utah sites: 52.6 to 67.4 cm; largest crown 10,071 cm2; stem 4.3 to 5.3 cm | C for the three sites I read of five |
| | range plots: medians 0.53, 0.83, 0.60 m high and 0.72, 0.97, 0.83 m wide | C: recomputed from the parsed rows over all units, 0.53, 0.82, 0.60 and 0.71, 0.93, 0.82 |
| | elevation, soil depth, precipitation of all three; Bonneville form | C (plant guide) |
| | cover: 8 to 11%, rarely over 25%, 25 to 40% in the Uintas | first two C, third C2 (FEIS) |
| | 60 to 65% of the foliage shed; basin over 1.5 m | C (Kolb and Sperry) |
| Bitterbrush | range plots 0.28, 0.53, 1.04 m high; 0.70, 1.16, 1.96 m wide | C: 0.28, 0.55, 1.05 and 0.62, 1.13, 1.79 over all units (99 plots, not their 54) |
| | leaf 4 to 20 by 2 to 12 mm, petals 5 to 9 mm, April to June, 1,220 to 2,775 m | C (UVU) |
| | 2 to 6 ft high, to 8 ft wide; some leaves stay in winter | C (guide). FEIS: leaf fall 14 to 18 November in Washington; the form has day 315 |
| Rabbitbrush | range plots 0.46, 0.62, 0.85 m; 0.53, 0.86, 1.37 m | C: 0.44, 0.65, 0.84 and 0.51, 0.84, 1.35 over all units |
| | leaf, heads 6.5 to 8.6 mm, 1,310 to 2,290 m, bloom late July to October, life 5 to 20 years | C |
| Blue elderberry | 2 to 4 (8) m, leaf 15 to 35 cm, leaflets 5 to 9, plate 4 to 20 (30) cm, fruit 5 to 6 mm | C (plant guide) |
| | Utah bloom July and August, fruit August to October | C (FEIS). USU says June or July, as the local photos do |
| Red elderberry | 3.2 m (1.5 to 5.8), 3 stems (1 to 7), 3.4 cm; Wasatch bloom mid June to early July, fruit late July to mid August; 0.94 to 0.98 m burned Idaho | C (FEIS) |
| Smooth sumac | clone 22 by 40 m, 0.94 m a year, 0.4 to 3 m, 15 years; panicle to 45 cm; Utah limit 2,290 m | C (FEIS). FEIS gives the species 0.5 to 6 m, so the form (mean 1.3 m) is at the low end |
| | leaf 30 to 45 cm, 11 to 31 leaflets of 5 to 10 cm | C (Oregon State) |
| Woods' rose | 0.2 to 2 (3) m; leaflets 5 to 7 (11), 1.5 to 3 (4) cm; petals 15 to 25 mm; hips 5 to 12 mm; 3,500 to 7,500 ft | C. FEIS: leaflets to 5 cm |
| Oregon grape | 2 to 20 cm, leaf 10 to 30 cm, 5 or 7 leaflets, 6 to 24 teeth, racemes 4 to 10 cm, berries 6 to 10 mm; leaflet 2 to 6 by 1 to 3 cm; 15 to 43 teeth | C (Wikipedia, KPU) |
| Coyote willow | leaf 50 to 124 mm, 3 to 15 ft, below 2,700 m; 60 to 160 by 4 to 11 mm; 2 to 5 in by 1/4 in | C |
| | clone to 325 m2 | C2 (FEIS cites the same area) |
| | stems per m2, stem and clone heights, clone means | X: the article page came back empty, its PDF refused (429). The density rests on the lane's reading of a bar chart |
| Dogwood | 1 to 3 m, 3 m wide, leaf 5 to 12 by 2.5 to 6.4 cm, stalk 13 to 25 mm; 10 to 15 ft wide; heads 1.5 to 2.5 in; fruit 1/5 and 1/3 in | C |
| | axis 21 and 37 cm, 5.55 leaves, 2.29 units, flowering 0.10 and 0.02, 9.55 mm, 10 stems per m2 | C (PMC2814749) |
| Colours | leaf rows for sagebrush, rabbitbrush, rose, willow, dogwood; crown 0.094 0.078 0.049 | C against `measured-optics.md` |

**Not checked:** the GBIF and iNaturalist counts and photo dates, the FIA cover of Oregon grape and rose, `composition.csv` and SSURGO shares, the staghorn sumac spectrum, the photo-based bark and twig colours, Red Butte Canyon willows (the site shows a robot check).

## Do the tests hold the form to the table?

All lane tests pass on pod 4 with plain rustc: sagebrush 8, rabbitbrush 7, elderberry 6, rose 4, Oregon grape 4, willow and dogwood 7 (with a two-line stand-in for `stw_ecology`). I then put one wrong value at a time into copies of the files:

| Wrong value | Caught |
|---|---|
| mountain sagebrush height x1.8; Wyoming leaf x2 | yes |
| rabbitbrush height x1.8; rose height x2 | yes |
| rabbitbrush bloom 60 days early or more; bitterbrush leaf 19 by 11 mm | **no** |
| blue elderberry height x0.4; its upper limit +1,000 m; sumac turning 24 days early | **no** |
| rose leaf x2; rose bloom 50 days early or more; Oregon grape bloom 76 days late | **no** |

So the generated sizes are held, but most leaf sizes, dates and elevations are guarded by nothing. Some far constants (Oregon grape's hidden ground, sumac clone cover, willow and dogwood means) are the form's own output: those tests keep near and far equal, they do not prove either.

## Sanity

Leaf colours lie inside the measured ranges, apart from those listed above. Days fit 1,300 to 3,000 m with the collector's shift (3.8 days per 100 m for spring bloom); red elderberry, given at 2,700 m, comes back to its own days there. All covers are below 1.
