# Second check of six rock tables: granite, alta, mineral-fork, till, alluvial-fan, bonneville

Lane `vt-rock-other`, night of 2026-12-25. Checked: `swarm/rock-granite` 9bc6a2c1, `rock-alta` 4170b2d1, `rock-mineral-fork` 6e8a69bd, `rock-till` 156767295, `rock-alluvial-fan` fd03aa42, `rock-bonneville` 11079bd0.
"Confirmed" = I opened the cited source again tonight and it gives this number, unit and rock. Values marked derived or estimate by the lanes, and their own lidar work, were not repeated.

**Result: no wrong value among those the engine draws tonight** (`swarm/col-rocks` 19cbf3f6: the granite's mean colour, and the tone factors of the granite, the Alta stock and the tillite). Six smaller faults, listed first.

## Faults, worst first

1. **granite, row**: `FORMATION.joints` leaves out the strongest set. The lane's own survey gives set 2 (dips 77 toward 148) 5.2 times uniform, set 1 (56 toward 263) 4.3, set 3 (66 toward 21) 3.2; the row holds sets 1 and 3. A second source backs set 2: B1977 p. 9 says the joint sets Crittenden mapped in this stock run like the dikes, N 5 W to N 10 E, N 40 to 60 E, N 80 E to E-W. Set 1 strikes N 7 W and set 2 N 58 E, both inside; set 3 strikes N 69 W, 21 degrees outside. The function `sets()` holds all three and picks by face, so only a reader of the row is misled. Replace `dip_az: 21.0, dip: 66.0` by `dip_az: 148.0, dip: 77.0`.
2. **till, boulder count**: the second Idaho count is of boulders over 25 cm, not 22.4. Welty: "A boulder was taken to begin at 25cm (~10in)", 30 (Pinedale) and 20 (Bull Lake) per 25 m2. Carried to 22.4 cm with the form's own power 3.6 that is 1.78 and 1.19 per m2, not 1.20 and 0.80. Means with Mitchell's 1.44 and 0.36: **1.61 and 0.77 per m2, the form has 1.30 and 0.58**. The form is 19 and 25 % low. Ground under stones on a young moraine would be 0.44 instead of 0.36.
3. **alta, joint faces**: the table says a pyrite and chlorite film lies on them "at nearly every outcrop". B1977 says it of the veins (type 7), and that "a small percentage of joints are coated". The stain share of 0.08 in the row is an estimate and can stay; do not raise it on this ground.
4. **alluvial-fan and bonneville, one stone in two colours**: "shale" is 0.255 / 0.209 / 0.169 (brown shale) in the fan and 0.103 / 0.105 / 0.103 (grey argillite) in the shore gravel. Both are true rows of `measured-optics.md`, but Big Cottonwood Creek carries one kind, and its fan and delta meet. For `BIG_COTTONWOOD` the grey one is right (argillite); for Emigration and Mill Creek the brown one.
5. **bonneville, gravel sizes**: all 13 size curves are copied correctly, but every Provo sample with stones over 1 m was left out: 8 of Bissell's 16 have 4 to 25 % by weight between 1 and 2 m. The table says "seven used" without saying that. The form cannot make the bouldery gravel of the canyon mouths.
6. **granite, link**: source 1 answers 404. The map is at https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-683/ofr-683.pdf (address from a search; the server did not answer me). The unit text is in the UGS map service, layer 2259, which I read.

## Value by value

| Table | Value | Verdict | What the source says |
|---|---|---|---|
| granite | medium light gray to medium gray; crystals 2 to 6 cm; minerals in order; weathers to grus | confirmed | UGS map service, Tlc: "megacrysts 1 to 2.5 inches (2-6 cm) across" |
| granite | crystals 2 to 10 cm, rare in the most felsic unit | confirmed | GSA 2007, 121158 |
| granite | "east-west and north-south joints are common" on Lone Peak | confirmed | UGS, Tlc |
| granite | sheets 1 to 25 ft over a depth of 75 ft | confirmed | Dale, Bulletin 738. Also: sheets go down to 140 ft there, and at Quincy the next one at 175 ft is "over 50 feet": the form's law gives 57 ft. The form stops at 25 m of depth |
| granite | sheets 3 to 6 ft at Yosemite, height to thickness 10 to 1 | confirmed | OFR 99-385 |
| granite | dark inclusions 10 cm to 1.5 m | confirmed | Webb 2019 poster |
| granite | sizes of 29 inclusions at Silver Lake | could not open | thesis 27853: the server refused, the web tool found it too large |
| alta | joints N 35 E and N 85 E, both 80 NW | confirmed | B1977 p. 8. The text layer writes "goo", "g5o", "19gO" (1980): its g is an 8, so 80 is the right reading |
| alta | about 250 stations; spacing 2 cm to over 1 m; under 1 to over 20 fractures per metre | confirmed | B1977 |
| alta | dikes: three trends, steep dips | confirmed | B1977 |
| alta | white dike 25 ft (7.6 m); great dike 180 ft (55 m); basic dike 6 to 20 ft, N 30 E; Grizzly dike at least 5 miles | confirmed | PP 201 |
| alta | white dike "creamy or yellowish white", conchoidal, no joint blocks | confirmed | PP 201 |
| alta | marble banded blue-gray and white, dolomite like loaf sugar; hornfels chocolate-brown | confirmed | PP 201 |
| alta | granodiorite pale to medium gray, light minerals four times the dark | confirmed | PP 201. Its grain of 2 to 3 mm: not found by text search |
| alta | aureole at most 1.25 km, stock 2 km wide | confirmed | Stearns 2020 |
| alta | Little Willow: rocks in order | confirmed | UGS, ZYlw. The amphibolite "cross-cuts" the other rocks there; the form lays it in belts along the foliation |
| alta | foliation, layer thickness, colours in words (Kohlmann) | could not open | 403 |
| mineral-fork | 20 to 40 % stones over 3 cm; most 3 to 15 cm; a few over 2 m; they do not touch | confirmed | Condie p. 1334 (PDF page 19) |
| mineral-fork | counts 21/19/1/3, 11/8/trace/38, 10/16/1/1 % and matrix 56, 43, 72 | confirmed | Condie, table 8, columns 6 to 8 |
| mineral-fork | tillite units 1 to 7 m, mean 3, followed to 75 m | confirmed | Condie. The form makes 1.05 to 4.97 m, so 5 to 7 m never occurs; the row's `hi: 7.0` is the greatest, not the 90th percentile |
| mineral-fork | 94 % of stones over 1 cm sedimentary; up to 800 m thick | confirmed | Link and Christie-Blick |
| mineral-fork | black sandstone, weathers reddish brown | confirmed | Bryant, through Macrostrat |
| mineral-fork | Baker GQ-241 (weathers dark brown to black, 1.2 m stones) | could not open | 403 |
| till | lowest moraines at 4,920, 5,100, 5,040, 5,080 ft; 600 ft relief; whitish and brownish boulders | confirmed | PP 454-D |
| till | soil 10YR 4/1 to 4/2, 5/4, 6/2 to 2.5Y 7/4 | confirmed | PP 454-D |
| till | ages 21.9 +- 2.0 and 16.8 +- 0.7 thousand years | confirmed | Laabs and Munroe |
| till | ice 450 to 850 and 500 to 800 ft deep, 12 miles, Reynolds Flat, aspen moraine | confirmed | UGS GeoSights |
| till | 36 and 9 boulders per 25 m2, slopes 25 and 15 degrees | confirmed | Mitchell. Welty has 17 / 23 and 19 / 16 degrees (inner / outer) |
| till | 30 and 20 boulders per 25 m2 over 22.4 cm | **wrong limit** | Welty: over 25 cm, see fault 2 |
| till | moraines up to 70 m, other till under 10 m, Neffs under 30 m; subangular to subround | confirmed | UGS, Qgmbc, Qgbc, Qgmp |
| fan | deposits start and end at 10 and 4 to 5 %, Facer 17 and 6 %; 50-ton boulder a quarter mile down | confirmed | OFR 83-635 |
| fan | run-out 1,300 to 3,000 ft; levees to 3 ft; lobes under 2 ft; stones to 3 ft | confirmed | Santaquin 2002, table 1; I did not see the 1,200 of the table, tributary 6 was cut off in my extract |
| fan | site slopes 6 to 13 %, at most 4.0 m, mostly under 0.5 m; silt and clay 38 to 79 %, clay 14 to 37 % | confirmed | Lips, tables 4 and 5 |
| fan | boulder size against distance | confirmed by eye | Lips, fig. 4: I read 91, 128, 253, 379, 613 m for the lane's 95, 115, 245, 380, 610 |
| fan | soil colours Kilburn, Harkers, Cleverly, Bingham, Borvant | confirmed | NRCS |
| fan | clast shapes and grading, Qaf1 to Qaf5, Qafy | confirmed | UGS map service, Sugar House |
| bonneville | shoreline heights (M-285 table 1) | could not open | the web tool found the PDF too large, the pod got no answer |
| bonneville | gravel, delta and lime cement, thicknesses 25, 20, 35, 40 m | confirmed | UGS, Qlgb, Qlgp, Qldp, Qldbg |
| bonneville | bench widths 25 to 75, 125 to 200, 300 to 900 m; scarps 35 degrees; 80 % quartzite at Bear Canyon | confirmed | Schofield 2004 |
| bonneville | thin coarse gravel over rock at Olympus; Provo delta foresets up to 25 degrees | confirmed | OFR 82-845 |
| bonneville | 80 % discs 1:3:5; bar 10 degrees; silt 27 degrees | confirmed | PP 257-B |
| bonneville | tufa 0.2 to 0.5 m, greyish white | confirmed | Felton 2006 |
