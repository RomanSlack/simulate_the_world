**Not for the Natural Present (ADR 0004); kept as reference only.** All three are introduced; `ecology/introduced_species_count` must stay 0.

# Russian olive, Siberian elm, tamarisk (ELAN, ULPU, TAMAR2)

Species agent `sp-elm-olive-tamarisk`, 2026-12-25, stopped early. There is no wiring section on purpose. The use of this page: telling
these trees apart from native ones in photos and lidar of the valley streams.

**measured**: printed by the source. **photo**: read by eye from dated iNaturalist records between 40.1 and 41.2 N, 111.7 and 112.2 W
(never read by the engine). **derived**: computed. **estimate**: judgement.

## How to recognise them in a reference photo

| Season (valley floor) | Russian olive | Siberian elm | Tamarisk | Kind |
|---|---|---|---|---|
| Late March to mid April | first small silver leaves 10 April | yellow-green seed clusters on bare twigs, 20 March to 11 April | bare to 22 April | photo |
| Late April to May | silver-grey crowns | papery pale seeds 24 to 30 April, in leaf | green from 25 to 28 April, pink sprays from 15 May | photo |
| Summer | grey to silver, leaves hang in rows | dark green, small leaves | feathery blue-green, some pink to October | photo |
| 17 to 31 October | still grey-green | green on 18 October, yellow on 31 October | yellow on 17 October | photo |
| November | grey-green to 14 November, thin and tan on 25 November | not found | orange on 13 November, bare red-brown stems on 16 November | photo |

So a grey-green or silver crown at the water in summer, or any crown still grey-green in mid November, is probably Russian olive.

## Numbers

| Quantity | Russian olive | Siberian elm | Tamarisk | Kind |
|---|---|---|---|---|
| Height | 1.8 to 9.7 m, 13 shelterbelts, plot means 3.2 to 6.8 m ([Zhou 2007][zh]); 3 to 7.6 m ([NRCS][nr]) | 9 to 18 m ([MN DNR][mn]); 21 m ([UNL][un]) | 1.8 to 7.9 m ([USU range][ur]); 1.5 to 7.6 m ([NCSU][nt]) | measured |
| Crown width over height | 0.79 to 1.45, median about 1.16, 6 crowns not cut by the frame | 0.71 from 50 ft over 70 ft ([UNL][un]); one photo 0.72 | 0.60, 0.97, 1.10 in three photos | photo, elm derived |
| Stems | over 92% of trees have several, three is commonest ([Zhou 2007][zh]) | mostly one | many from one foot | measured; elm, tamarisk photo |
| Trunk diameter over height | median 0.028, plots 0.013 to 0.037 ([Zhou 2007][zh], table 1) | not found | not found | derived |
| Leaf | 3.8 to 7.6 cm ([USU][uo]); 2.5 to 10 cm by 1.3 to 3.8 cm ([NRCS][nr]) | 2.5 to 7.6 cm by 0.8 to 2.5 cm ([USU][ue]) | scales to 1.6 mm ([USU range][ur]) | measured |
| Leaf colour | green-grey above, silver below ([NRCS][nr]) | dark green ([USU][ue]) | blue-green ([USU][ut]) | measured (words) |
| Leaf area index | not found | not found | 2.54 at cover 0.80, at most 3.7 ([USGS][la]) | measured |
| Bark | grey-brown, shallow furrows, narrow plates ([USU][uo]) | grey, rough, shallow furrows ([USU][ue]) | grey, smooth ([USU][ut]) | measured (words) |
| Elevation | to about 2,400 m ([NRCS][nr]) | not found | 1,280 to 2,130 m in Utah ([USU range][ur]) | measured |

On the Jordan River: olive and tamarisk are "common in the Jordan River system" ([Utah guide, 2023][jr]); near 4800 South Russian olive is among
the "most prevalent invasive species" ([Jordan River Commission][jc]). No cover figure was found.

## Not found or not opened

Leaf spectra of all three (the USGS library file could not be fetched), so every colour number in the form file is an estimate from stand-ins.
FEIS, the urban tree database and the Colorado tamarisk biomass paper refused the reader. Not checked: which reference photos or lidar
tiles of other lanes show these trees.

Form file, unwired: `layers/trees-broadleaf/src/forms/elm_olive_tamarisk.rs`. 7 tests pass with `rustc --test`; they were not seen to fail on wrong values.

[zh]: https://agroforestryfarm.unl.edu/sites/unl.edu.ianr.snr.agroforestry-research-farm/files/media/file/2007-zhou-et-al-ag-ecological-modelling.pdf
[nr]: https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_elan.pdf
[mn]: https://dnr.state.mn.us/invasives/terrestrialplants/woody/siberianelm.html
[un]: https://snr.unl.edu/data/trees/identification/basictree.aspx?sid=25
[ur]: https://extension.usu.edu/rangeplants/shrubs-and-trees/saltcedar
[nt]: https://plants.ces.ncsu.edu/plants/tamarix-ramosissima/
[uo]: https://extension.usu.edu/treebrowser/catalog/russian-olive
[ue]: https://extension.usu.edu/treebrowser/catalog/elm-siberian-chinese
[ut]: https://extension.usu.edu/treebrowser/catalog/tamarisk-salt-cedar
[la]: https://www.usgs.gov/publications/wide-area-estimates-saltcedar-tamarix-spp-evapotranspiration-lower-colorado-river
[jr]: https://www.utah.gov/pmn/files/1189889.pdf
[jc]: https://jordanrivercommission.gov/noxious-weed-management-efforts/
