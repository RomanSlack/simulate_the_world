# Second check: balsamroot and lupine, penstemon and paintbrush, geranium and columbine, ferns, cattail and bulrush

By `vt-flowers`, 2026-12-25. Tables read from `origin/swarm/sp-*` at 5c2c1a73b, 3baf6aeca, 7a7c1445f, e9ee6f715, 2b65ee13f; the collector at c3b8db16f. Nothing was rendered or built.

**confirmed**: the source was opened again here and says it. **search text**: only a search engine's text of the page was read. **not opened**: the source refused or did not load.

## Wrong or missing

| # | Where | Now | Should be | Evidence |
|---|---|---|---|---|
| 1 | `balsamroot_lupine.rs`, `LUAR3.habitat`, aspen | 0.65: 1.63 plants per m2, 12 % cover | 0.12: 0.30 per m2, 2.3 % | Mueggler 1988, table 2 and appendix F, all 2,137 aspen stands: *Lupinus argenteus* 30 % of stands, 7 % cover where present, so 2.1 % mean. The table says "not found" |
| 2 | same file, `BASA3.habitat`, aspen | 0.2: 0.20 per m2, 3 % | 0.02: 0.02 per m2, 0.3 % | same source: 2 % of stands, 4 % cover, so 0.1 % mean |

The new cover values are arithmetic (density x drift share x weight x hidden area), not a run. The geranium table used the same source the right way (45 % of stands, 7 %).
| 3 | wiring on `swarm/col-herbs`, `flowers.slang` and `place.rs` | withered leaves keep the green of `rgbt[0]`; on 25 June at 1,400 m 81 % of balsamroots stand green | brown, 0.227 / 0.157 / 0.096, since about day 171 | the table's leaf days and `leaves_on`; read in the code, not rendered |

Sent to `col-herbs` at 00:54 (1, 2) and 00:57 (3). All three are in its 64a1d022d; I read that change and it matches, but did not run or see it.

Smaller, not wired tonight:

- `PEHUB` (low penstemon): the table says leaf and throat "not found". Flora of North America (search text) gives basal leaves of var. *brevifolius* 15 to 67 mm by 4 to 20 mm, cymes of 2 to 6 flowers, and a throat of 3 to 6 mm for the species. The form has one leaf of 22 by 7 mm and a throat of 2.4 to 3.9 mm: basal leaves too short, throat narrow.
- `CALI4`: the beak is 9 to 21 mm in the text read here, 9 to 24 in the table. The form does not use the upper end.
- Geranium bloom ends on day 238 at 1,500 m. With 3.3 days per 100 m that is 8 October at 2,800 m, while Utah State University says May through August for both species. The records' 90 % day (244) is measured, but one uphill rate for the end of the season is doubtful; not changed.
- Hardstem counts marked "unburned" come from heron and egret colonies at Bear River. The burned stand had 40 % dead stems after 16 months. 57 to 61 % dead is right for old stands, not for every stand.

## Values opened again

| Table | Confirmed at the source | Search text only | Not opened here |
|---|---|---|---|
| balsamroot, lupine | stalk 15 to 80 cm, blade 5 to 45 by 1.5 to 15 cm, 8 to 25 rays of 20 to 60 mm, disc 12 to 25 mm (NRCS); head 6.3 to 10 cm, 39 shoots, up to 12.8 stalks, plot heights, 15.4 and 6.8 % cover, 3 and 0.1 to 0.3 plants per m2, Utah 1,340 to 3,020 m, full bloom at Dubois 28 May (Gucker and Shaw); lupine 18 to 91 cm, 6 to 9 leaflets of 2 to 7 cm, spike 5 to 24 cm, 1,920 to 3,290 m (NPSNM); leaflets 5 to 10 mm wide, flowers 10 to 15 mm (SDSU); 54.1 flowers on 16.0 cm, 31.3 on 9.7 cm (Wheeler) | | flowering records (iNaturalist), Dunn, Schneider |
| penstemon, paintbrush | *P. cyananthus* 20 to 70 cm, *P. humilis* var. *brevifolius* 5 to 25 cm (OSU); Wyoming paintbrush 18 to 100 (200) cm, head 4 to 20 by 2 to 7.5 cm; desert paintbrush 15 to 45 cm, head 2.5 to 15 by 1.5 to 5.5 cm, 10 % of sugar from the host (Wikipedia) | whorls 4 to 12, cymes 3 to 7, corolla 16 to 25 (28) mm, throat 6 to 11 mm; rosy paintbrush 25 to 60 cm, head 2.5 to 15 by 1.5 to 4.5 cm, calyx 15 to 25 mm | herbarium and photo records (GBIF), photo colours |
| geranium, columbine | all sizes, elevations and counties from A Utah Flora for the five species; the pale columbine as "common", the blue as "less common"; western columbine not listed for Salt Lake, Utah, Wasatch or Summit; mean 52 cm for Richardson's (Shaw); 60 to 90 cm, stalks 10 to 30 cm (Jones and Jones); aspen, all stands: 45 % (7 %), 5 % (6 %), 10 % (1 %), 5 % (4 %) (Mueggler); red autumn leaves (Saskatchewan) | | Nebeker, Alta guide, the 467 records |
| ferns | bracken type: 13 stands, 1,800 to 2,600 m, 100 % (56 %), 1,762 kg/ha (Mueggler); blade 54.6, stalk 48.7, pinnae 38.2 and 31.3 cm, 8.9 pairs, 6 to 10 fronds per m2 (Zenkteler and Nowak); 0.68 and 0.96 m, 898 and 1,259 cm2 (Baer); 1.06, 0.59, 0.65, 0.89, 0.91 m (Whitehead); 0.5 to 0.6 m, 0.6 to 4.1 fronds per m2 (McDonald); rock fern sizes (NYBG, Minnesota Wildflowers) | | share per national forest (appendix C), Missouri page, GBIF records |
| cattail, bulrush | leaf 6 to 29 mm, spike 18 to 50 mm and six times as long, 21 and 10.4 shoots per m2, depths, 1.13 % salt (FEIS); Bear River counts; stem 10 to 20 mm (NRCS); alkali bulrush 15 dm; 3 of 1,779 shoots flowered, 12.7 to 43.9 per m2, 7.5 and 9.1 green leaves (Dickerman); spikelets and bracts (Minnesota Wildflowers, Kansas) | | leaf twist (Zhao 2015, page blocked), mean leaf width 15.05 mm (PMC page blocked), muskrat sources, BOMA7 sheet |

Table against form, compared by reading: no number typed over wrongly was found in the constants of the five form files.

## Tests

Run on stw-pod4 with rustc 1.92 -O, unchanged files: 6, 6, 7, 10 and 8 tests, all pass. The geranium far-mean test hit my 250 s limit on the full pod and passed in a second run (8 s of processor time). I then put seven wrong values into copies: balsamroot height and head, penstemon height, geranium height, columbine spur, bracken blade, cattail spike. Each made at least one test fail.

What the tests do not hold: densities and cover per community against a source (both findings above passed), `HIDES_M2` and crown radii (the form's own output, a guard against drift only), and every petal colour.

## Colour, season, cover

- Leaf greens have G/R between 1.09 (balsamroot, grey and hairy like sagebrush, 1.07) and 1.42, and lie near measured leaves. Cattail and columbine use the measured cattail leaf exactly. Petals are estimates in all five tables, and say so.
- Peak bloom, moved uphill at 3.3 days per 100 m: balsamroot 14 April to 14 May at 1,500 m; lupine 9 July to 2 August at 2,700 m; rosy paintbrush late July to mid August at 3,000 m; columbine 11 to 30 July at 2,950 m. All plausible for the Wasatch.
- Cover per community is below 1 everywhere; the largest is bracken in its patches, 0.56.
