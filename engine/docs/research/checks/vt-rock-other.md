# Second check of six rock tables: granite, alta, mineral-fork, till, alluvial-fan, bonneville

Lane `vt-rock-other`, night of 2026-12-25. Checked: `swarm/rock-granite` 9bc6a2c1, `rock-alta` 4170b2d1, `rock-mineral-fork` 6e8a69bd, `rock-till` 156767295, `rock-alluvial-fan` fd03aa42, `rock-bonneville` 11079bd0, and the wired copies on `swarm/col-rocks` 19cbf3f6.
"Confirmed" = I opened the cited source again tonight and it gives this number, unit and rock. Values the lanes mark derived or estimate, and their own lidar work, were not repeated. No app build, no render.

**Result: no number was typed over wrongly.** The granite's colour, the only row colour drawn by default, is where the sources disagree (point 1). The rest are small.

## Points, worst first

1. **granite, colour: the sources disagree, and the table shows one side.** The UGS says medium light gray to medium gray (N6 to N5, luminance 0.30 to 0.20); the table takes 0.226 fresh, 0.209 on a natural face. USGS PP 201, on the same stock: the main facies "is very light gray in general tone, though not much lighter than some parts of the Alta stock", in sum "a light-gray rock"; Kohlmann calls it "a very light-colored rock". By satellite (the `seen` column of `formation_table.rs`) granite cells are 1.30 times as bright as the quartzite class (class mean weighted by rock area); the end members give 1.03. Plants and shade are in that 1.30. Against it: the blind review of place-granite finds sunlit granite already too bright on the picture, probably the exposure. **So keep 0.233 / 0.207 / 0.162 now**, and test about 0.29 / 0.25 / 0.20 (N6) once the exposure is settled.
2. **granite, row**: `FORMATION.joints` leaves out the strongest set. The lane's survey gives set 2 (dips 77 toward 148) 5.2 times uniform, set 1 (56 toward 263) 4.3, set 3 (66 toward 21) 3.2; the row holds 1 and 3. B1977 p. 9 says the joint sets Crittenden mapped in this stock run like the dikes: N 5 W to N 10 E, N 40 to 60 E, N 80 E to E-W. Set 2 strikes N 58 E, inside; set 1 N 7 W, 2 degrees outside; set 3 N 69 W, 21 degrees outside. `sets()` holds all three, so only a reader of the row is misled. Replace `dip_az: 21.0, dip: 66.0` by `dip_az: 148.0, dip: 77.0`.
3. **till, boulder count**: the second Idaho count is of boulders over 25 cm, not 22.4. Welty: "A boulder was taken to begin at 25cm (~10in)", 30 (Pinedale) and 20 (Bull Lake) per 25 m2. Carried to 22.4 cm with the form's power 3.6: 1.78 and 1.19 per m2, not 1.20 and 0.80. Means with Mitchell's 1.44 and 0.36: **1.61 and 0.77 per m2; the form has 1.30 and 0.58**. Stones would then cover 0.44 of a young moraine instead of 0.36. But the lidar speaks against raising the count alone, see the end.
4. **alta, joint faces**: the table says a pyrite and chlorite film lies on them "at nearly every outcrop". B1977 says that of the veins, and that "a small percentage of joints are coated". The row's stain share of 0.08 is an estimate and can stay; do not raise it on this ground.
5. **bonneville, gravel sizes**: all 13 size curves are copied correctly (compared with the page images), but every Provo sample with stones over 1 m was left out: 8 of Bissell's 16 have 4 to 25 % by weight between 1 and 2 m. The table says "seven used", not which kind is missing. The form cannot make that bouldery gravel.
6. **alluvial-fan and bonneville**: "shale" is 0.255 / 0.209 / 0.169 (brown shale) in one and 0.103 / 0.105 / 0.103 (grey argillite) in the other, though a creek's fan and its delta hold the same stones. Both are rows of `measured-optics.md`; which one fits which canyon was not checked.
7. **mineral-fork**: tillite units are 1 to 7 m; the form makes 1.05 to 4.97 m, and the row's `hi: 7.0` is the greatest, not the 90th percentile.
8. **alta**: the UGS says the amphibolite "cross-cuts" the other rocks; the form lays it in belts along the foliation.
9. **granite, link**: source 1 answers 404; a search gives https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-683/ofr-683.pdf (not opened: no answer). I read the unit text in the UGS map service, layer 2259.

## Do the tests hold the forms to the tables?

All 51 tests of the six files pass on pod 4 (7, 10, 8, 10, 7, 9). Then I put wrong values in, one at a time, and ran each file's tests:

| Form | Wrong value | Seen? |
|---|---|---|
| granite | joint set 2 turned by 90 degrees | yes, by the lidar's cleft counts |
| granite | row: joint direction and dip of the second set | **no** |
| granite | weathered colour 1.6 times too bright | **no** (drawn tonight; a test is proposed below) |
| alta | foliation turned by 180 degrees | yes |
| alta | row: joint direction; weathered colour 1.6 times | **no, no** |
| mineral-fork | matrix colour 0.6 times | yes, against the June satellite value |
| till | pale boulders 1.7 times too bright | **no** |
| till | count 1.61 per m2 | yes, so the test holds the wrong 22.4 cm reading |
| alluvial-fan | fresh earth 1.5 times too bright; quartzite and shale shares of Big Cottonwood exchanged | **no, no** |
| bonneville | shoreline 50 m too high; one size curve shifted by a class | yes, yes |
| bonneville | soil colour 2 times too bright | **no** |

So shapes, counts and heights are held to outside numbers; colours are not, except in the tillite. The far-against-near tests cannot see a wrong colour, since both sides use it. The fan's test of fresh ground allows a factor 1.6: the form gives 0.080 and 0.044 where its table has 0.097 and 0.066 (1 and 10 km2).

Tried, passes, and fails on the wrong colour; for `row_agrees_with_the_form` in granite.rs, after `FORMATION.check().unwrap();`:

```rust
for (m, want) in FORMATION.mean_rgb().into_iter().zip([0.233, 0.207, 0.162]) {
    assert!((m / want - 1.0).abs() < 0.02, "far colour {m} for {want}");
}
```

## Sanity

- Mean colours (computed from the rows) against `measured-optics.md`: granite 0.233 / 0.207 / 0.162 and Alta 0.215 / 0.192 / 0.150 lie inside `rock_granite` (0.162 to 0.303 in red). Clayton Peak 0.142 / 0.129 / 0.102 lies below it, on one diorite sample. Marble 0.500 / 0.466 / 0.396 lies above `rock_limestone_grey` (up to 0.398 in red), on two samples of its own. Little Willow 0.194 / 0.158 / 0.117, hornfels 0.132 / 0.102 / 0.075, tillite 0.133 / 0.103 / 0.070, till 0.208 / 0.176 / 0.143: no row for these rocks there.
- The Munsell colours used for soils give the right luminance for values 2 to 6 (0.031, 0.064, 0.117, 0.193, 0.293).
- Every cover is below 1. Heights fit: tillite 1,975 to 3,350 m, moraines from 1,500 m, shorelines 1,295 to 1,595 m.
- Wired copies on col-rocks: the same as the lanes' files but for the include lines, one pair of brackets and a blank line.

## Value by value

| Table | Value | Verdict | What the source says |
|---|---|---|---|
| granite | medium light gray to medium gray; crystals 2 to 6 cm; order of minerals; weathers to grus; E-W and N-S joints common on Lone Peak | confirmed, but see 1 | UGS map service, Tlc |
| granite | crystals 2 to 10 cm, rare in the most felsic unit | confirmed | GSA 2007, 121158 |
| granite | sheets 1 to 25 ft over a depth of 75 ft | confirmed | Dale, Bulletin 738. Sheets go down to 140 ft there; at Quincy, 175 ft down, the next is "over 50 feet": the form's law gives 57 ft. The form stops at 25 m |
| granite | sheets 3 to 6 ft at Yosemite, height to thickness 10 to 1 | confirmed | OFR 99-385 |
| granite | dark inclusions 10 cm to 1.5 m | confirmed | Webb 2019 |
| granite | sizes of 29 inclusions at Silver Lake | could not open | thesis 27853 refused or too large |
| alta | joints N 35 E and N 85 E, both 80 NW | confirmed | B1977 p. 8. The scan writes "goo", "g5o", and "19gO" for 1980: its g is an 8 |
| alta | about 250 stations; spacing 2 cm to over 1 m; under 1 to over 20 fractures per metre; dike trends | confirmed | B1977 |
| alta | dike widths 25, 180, 6 to 20 ft; N 30 E; Grizzly dike at least 5 miles; white, conchoidal | confirmed | PP 201 |
| alta | marble banded blue-gray and white, like loaf sugar; hornfels chocolate-brown; granodiorite pale to medium gray, light minerals four times the dark | confirmed | PP 201. Grain of 2 to 3 mm: not found by text search |
| alta | aureole at most 1.25 km, stock 2 km | confirmed | Stearns 2020 |
| alta | Little Willow: rocks in order | confirmed | UGS, ZYlw |
| alta | foliation N 25 E, 40 NW and N 20 E, 60 NW; amphibolite 60 to 250 m, dark brown, black to dark green fresh; gneiss grey to tan; migmatite medium brown from a distance; pebbles 1.5 to 15 cm; no regional joint pattern | confirmed | Kohlmann 1980 (the repository's file link works where the page refuses). Layers of 2 to 10 cm: not found by text search |
| alta | laboratory colours | not checked | the spectra are not on this machine |
| mineral-fork | 20 to 40 % stones over 3 cm; most 3 to 15 cm; a few over 2 m; they do not touch | confirmed | Condie p. 1334 |
| mineral-fork | 21/19/1/3, 11/8/trace/38, 10/16/1/1 % and matrix 56, 43, 72 | confirmed | Condie, table 8, columns 6 to 8 |
| mineral-fork | units 1 to 7 m, mean 3, followed to 75 m | confirmed | Condie |
| mineral-fork | 94 % of stones over 1 cm sedimentary; up to 800 m | confirmed | Link and Christie-Blick |
| mineral-fork | black, weathers reddish brown; at Rock Canyon gray to brown, weathers dark brown to black, stones to 4 ft | confirmed | Bryant through Macrostrat; Baker GQ-241 |
| till | moraines at 4,920, 5,100, 5,040, 5,080 ft; 600 ft relief; whitish and brownish boulders; soil 10YR 4/1 to 4/2, 5/4, 6/2 to 2.5Y 7/4 | confirmed | PP 454-D |
| till | ages 21.9 +- 2.0 and 16.8 +- 0.7 thousand years | confirmed | Laabs and Munroe |
| till | ice 450 to 850 and 500 to 800 ft deep, 12 miles, Reynolds Flat | confirmed | UGS GeoSights |
| till | 36 and 9 boulders per 25 m2, slopes 25 and 15 degrees | confirmed | Mitchell. Welty has 17 / 23 and 19 / 16 degrees, so the older ridges are not always gentler |
| till | 30 and 20 per 25 m2 over 22.4 cm | **wrong limit** | Welty: over 25 cm |
| till | moraines to 70 m, other till under 10 m, Neffs under 30 m; subangular to subround | confirmed | UGS, Qgmbc, Qgbc, Qgmp |
| fan | deposits start and end at 10 and 4 to 5 %, Facer 17 and 6 %; 50-ton boulder a quarter mile down | confirmed | OFR 83-635 |
| fan | 6 to 8 degrees near the head, 2 to 3 at the toe | confirmed | MP 05-6 |
| fan | run-out 1,200 to 3,000 ft; levees to 3 ft; lobes under 2 ft; stones to 3 ft | confirmed | Santaquin 2002 |
| fan | site slopes 6 to 13 %; at most 4.0 m, mostly under 0.5 m; silt and clay 38 to 79 %, clay 14 to 37 % | confirmed | Lips, tables 4 and 5 |
| fan | boulder size against distance | confirmed by eye | Lips, fig. 4: I read 91, 128, 253, 379, 613 m for the lane's 95, 115, 245, 380, 610 |
| fan | soil colours of five series | confirmed | NRCS |
| fan | clast shapes and grading | confirmed | UGS map service, Sugar House |
| bonneville | shorelines at 1573 to 1595 and 1466 to 1478 m | table 1 of M-285 not opened; supported | OFR 82-845: 5,220 ft (1591 m) on the salient north of the city, about 4,820 ft (1469 m) for a Provo delta of the valley |
| bonneville | Gilbert 1295 to 1297 m; older mapping near 1305 m unsupported | confirmed | MP 14-3 |
| bonneville | gravel grading, lime cement, thicknesses 25, 20, 35, 40 m | confirmed | UGS map service |
| bonneville | bench widths 25 to 75, 125 to 200, 300 to 900 m; scarps 35 degrees; 80 % quartzite at Bear Canyon | confirmed | Schofield 2004 |
| bonneville | thin coarse gravel over rock at Olympus; Provo delta foresets up to 25 degrees | confirmed | OFR 82-845 |
| bonneville | 80 % discs 1:3:5; bar 10 degrees; silt 27 degrees | confirmed | PP 257-B |
| bonneville | tufa 0.2 to 0.5 m, greyish white; Bingham lime from 0.46 m | confirmed | Felton 2006; NRCS |

## The till count: do not change it alone

I tried it: `Till::Moraine => 1610`, `Till::Old => 770`, `cover: 0.441` and the test's ranges moved to 1.44 to 1.78 and 0.36 to 1.19. Nine tests pass, one fails: blocks standing over 0.7 m then come 15.5 per hectare, over the test's limit of 14.4, which is already three times the lidar's 4.8. So the lidar speaks against more large blocks. The two agree better with a steeper size law: with a power of 3.8 (the lidar alone gives 3.8 to 4.1) the corrected count is about 1.63 per m2 over 22.4 cm, with about a fifth fewer tall blocks than today (by the size law, not run). That needs `PER_CELL` computed again. Until then the count stays, and only the table's words "over 22.4 cm" for Welty are wrong.
