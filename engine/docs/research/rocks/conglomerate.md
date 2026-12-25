# Red conglomerates behind the range: Wasatch and Echo Canyon formations

Lane `rock-conglomerate`, 2026-12-25. Form: `layers/geology/src/forms/conglomerate.rs`. Marks: **measured** (a source or our own data gives it), **derived** (the sum is shown), **estimate** (judgement).

In one line: rounded, pale, many-coloured stones packed in a reddish brown sandy matrix. The Wasatch Formation is ribs of pebble and cobble conglomerate between red sandstone and mudstone on brushy slopes; the Echo Canyon Conglomerate is coarser and stands in bold red-brown cliffs.

## Sources opened

- **[U]** Utah Geological Survey, Fort Douglas quadrangle (OFR-767), unit texts Tw, Tcu, Tcl, Kk, Kkp, read from the [map service, layer 3970](https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/3970).
- **[M]** [Mullens 1971](https://pubs.usgs.gov/bul/1311d/report.pdf), USGS Bulletin 1311-D: Echo Canyon, Evanston and Wasatch formations from East Canyon to Echo and Lost Creek.
- **[B]** Bryant 1990, USGS I-1944 (Salt Lake City 30' x 60'), unit texts and polygons through [Macrostrat](https://macrostrat.org/api/v2/geologic_units/map?lat=40.99&lng=-111.44&format=json) (source 251), asked on a grid of 456 points.
- **[G]** [Granger 1953](https://pubs.usgs.gov/circ/1953/0296/report.pdf), USGS Circular 296: City Creek to Parleys Canyon.
- **[S]** our own data on pod 7: June albedo `terrain/albedo/v4-june` and rock field v21q, level 18, sampled inside the polygons of [B].
- **[W]** [Utah Geological Survey, The Witches near Echo](https://geology.utah.gov/map-pub/survey-notes/geosights/the-witches).

Not opened (refused or too large): Geolex, Crawford 1979 abstract, UGS OFR-653 (Ogden) and M-285 as PDF. DeCelles 1994 and 1988 were seen only as search results. Search results quote beds of 1 to 20 m for the Weber Canyon Conglomerate; not used.

## Where it is: the brief needs two corrections

| Quantity | Value | Mark, source |
|---|---|---|
| Wasatch, conglomerate part | 40.785 to 40.90 N, 111.73 to 111.62 W: the ridges between Emigration, City Creek and East Canyon, north of Parleys Canyon | measured [B], grid of about 2.2 km |
| Wasatch, mixed part | from 40.82 N, 111.57 W north and east | measured [B] |
| Echo Canyon Conglomerate | from about 40.92 N north: East Canyon, Henefer, Echo | measured [B] |
| Along the road in Parleys Canyon | neither: Kelvin and Frontier formations (red mudstone, brown sandstone, their own conglomerates) and older red beds | measured [B], [U] |
| State map (SGMC) | names Echo Canyon and Henefer at 40.81 N, 111.55 W, where [B] has the conglomerate of the Frontier Formation | measured, both read through Macrostrat |
| Thickness | Wasatch 150 to 1,500 m; Echo Canyon 430 to 945 m | measured [U], [B], [M] |

So the red rock of Parleys Canyon is mostly Kelvin mudstone, and the Echo Canyon cliffs lie outside the Valley View. The form gives both formations; the Wasatch row is the one a visitor meets first, on the skyline north of Parleys.

## Stones

| Quantity | Wasatch | Echo Canyon (East Canyon to Croydon) | Mark, source |
|---|---|---|---|
| Usual size | average about 5 cm (2 in) | "cobble and large-boulder"; "most less than 18 inches" (46 cm) | measured [M] |
| Large | up to 46 cm "common locally"; "occasional" up to 2 m [U] | up to 4.3 m (14 ft) in the lowest part [M]; 3 m [B]; 2.7 m [W] | measured |
| Quartzite | "dominantly"; set to 55 % | 30 % (over 75 % five miles up Echo Canyon) | Echo measured [M]; Wasatch number estimate |
| Sandstone | set to 22 % | set to 43 % | estimate; [B] calls it predominant in Echo |
| Limestone and dolomite | "much"; set to 20 % | set to 27 % | estimate; [M] gives 70 % for carbonate and sandstone together, [B] calls limestone sparse |
| Gneiss | 3 %, only near its own outcrops | none | estimate after [M], [U] |
| Shape | subangular to rounded; quartzite rounded | angular to subrounded | measured [U], [M] |
| Area share of stones in a conglomerate bed | 55 % | 60 % | estimate: "clast- to matrix-supported" [U] |
| Middle size by area | 5 cm | 10 cm | Wasatch: [M]'s average read as this; Echo: estimate |

## Beds

| Quantity | Wasatch | Echo Canyon | Mark, source |
|---|---|---|---|
| Conglomerate beds | up to 3 m [U]; packets of 1 to 60 m [M] | thickness not found | measured |
| Shape | "commonly lenticular", fining upward to pebbles and sand | discontinuous lenses of coarse sandstone | measured [U], [B] |
| Share of thickness: conglomerate, sandstone, mudstone | 45, 35, 20 % | 90, 8, 2 % | estimate: [M] "scattered beds of finer material" for Echo |
| Bed thickness in the form | 0.5 to 2.5 m, mean 1.5 | 1 to 5 m, mean 3 | estimate inside the lines above |
| Dip | "nearly flat-lying" [G] at Parleys Canyon | varies, folded | measured; the 5 degrees in the row is an estimate, its direction too |
| Face | "heavily vegetated rubbly slopes with coarser beds typically forming ribs and ledges" [U] | "bold cliffs" [M]; pillars where a harder pale bed caps a softer red one [W] | measured, words |

## Colour

Linear Rec.709.

| Quantity | Value | Mark, source |
|---|---|---|
| Matrix, Wasatch | "reddish brown" medium sand with silt and clay [U]; 0.250 / 0.140 / 0.092 | words measured, numbers estimate |
| Matrix, Echo Canyon | "dominantly reddish brown" [M]; "pale red to yellowish gray" [B]; 0.270 / 0.165 / 0.110 | words measured, numbers estimate |
| Whole Wasatch | "light red, light gray, grayish red-purple, moderate reddish orange to pale brown" | measured [U], words |
| Tan quartzite, limestone | 0.241 / 0.198 / 0.138; 0.268 / 0.246 / 0.217 | from `mineral-fork.md` |
| Purple and red quartzite | 0.230 / 0.160 / 0.145 | estimate between the fresh and weathered Mutual rows |
| Sandstone stones | 0.322 / 0.240 / 0.152 | weathered Nugget, `nugget_ankareh.rs` |
| Sandstone and mudstone beds, Wasatch | 0.260 / 0.175 / 0.115; 0.215 / 0.125 / 0.072 | weathered Ankareh, `nugget_ankareh.rs` |
| Sandstone lenses, Echo Canyon | 0.300 / 0.215 / 0.145 | estimate |
| Gneiss | 0.250 / 0.221 / 0.188 | fresh Farmington gneiss, `farmington.rs` |

**Check from orbit [S].** Plain fit of June albedo against the engine's rock share: Wasatch (235 cells over 0.2 rock) 0.159 / 0.120 / 0.063, its conglomerate part 0.148 / 0.111 / 0.054. The same kind of fit gives 0.147 / 0.112 / 0.063 for the range's quartzite (`mineral-fork.md`), whose row is 0.241 / 0.198 / 0.138. So the red band brightness of the Wasatch is 1.08 times the quartzite's; the form's formation mean, 0.250 / 0.166 / 0.113, is 1.04 times. **The hue does not agree:** red over green is 1.50 in the form and 1.32 from orbit. The cells are nearly all plants, which pull it toward green, but the form may be too red by up to that much. For Echo Canyon the fit rests on 43 cells and is not used.

## What the engine draws there today

- **Hardly any rock.** Mean rock share inside the conglomerate part of the Wasatch is 0.003; 2 of 31,896 level-18 cells are more than half rock (all Wasatch: 13 of 215,121; Echo Canyon: 3 of 4,865). "Heavily vegetated rubbly slopes" [U] fits a low share, but the ribs and ledges [U] and the bold cliffs [M] are missing.
- **The wrong class where there is some.** The conglomerate part is class 2 (quartzite) in 85 % of its cells, so it takes pale quartzite with quartzite joints and no stones. The mixed part is class 4 (shale) in 94 %, and class 4 has no rock colour, so no rock is drawn at all. Measured [S].
- What a visitor misses: a red ground (red over green about 1.5 instead of 1.2) with pale round stones, about half of the face, 1 to 25 cm.

## The form

- `WASATCH`, `ECHO_CANYON`: a `Unit` each. `row` is the collector's `Formation` for a conglomerate bed (what crops out).
- `at(point, seed, classes)`: the stone at a point. It uses the clast field of `mineral_fork.rs` and adds none of its own. That field holds 43 % stones, a conglomerate needs 55 to 60, so a size class is looked up in one to three layers (other seeds) and a hash of the stone's id drops the surplus and gives the kind.
- `bed(height, patch, seed)`: the lenses of `mineral_fork.rs`, with kinds and thickness of their own.
- `colour`, `ground_rgb(classes)`, `unit_rgb()`: near colour, colour between the drawn stones, far mean of all beds.

Known limits: a stone cut by a larger one shows as a crescent, more often than in the tillite; a stone at a bed's edge is cut flat; stones are smooth ellipsoids, while those of Echo Canyon should be angular to subrounded; the field ends at 2.4 m, so the 3 to 4 m boulders are missing; stones have no preferred lie.

Cost: 32 cell lookups for all ten classes in Wasatch, 42 in Echo Canyon, against 20 in the tillite. With a 2 cm footprint 20 and 30.

## Tests

`rustc --test` on the pod with `formation.rs` and `mineral_fork.rs` of `swarm/col-rocks` beside it. Held to the table: stone share and share per class, kinds, sizes, bed shares and thickness, brightness and hue bounds from orbit, far mean against near mean at four footprints (1 %). Nine wrong values were tried one at a time (stone kinds, a digit of `keep`, a lost layer, bed scale, bed shares, grey matrix, sandstone colour, stones cut to 95 %, a row size): each fails at least one test. Not held by a test: the exact matrix, red quartzite and gneiss colours inside those bounds, joints, blocks, lichen.

## Wiring

1. Needs `formation.rs` and `forms/mineral_fork.rs` of `swarm/col-rocks`. In `forms/mod.rs`: `pub mod conglomerate;`.
2. `tools/build_formation.py`: `BOX` ends at 40.78 N and must reach 40.91 for the Wasatch part; `NAME`: `("Conglomerate dominant of Wasatch", "wasatch-conglomerate")` and `("Echo Canyon", "echo-canyon")`; `SYMBOL`: `"Tw": "wasatch-conglomerate"`. Class 2 has all seven codes in use, so the code word needs a fourth bit or a class of its own: the collector's decision.
3. `formation_table.rs`: `Some(&conglomerate::WASATCH.row)` and `Some(&conglomerate::ECHO_CANYON.row)` (compiled in a static on the pod).
4. Far colour of the rock: `unit_rgb()`, not `row.mean_rgb()`, where all beds are shown.

## Not found

Joint spacing, size of fallen blocks, how far stones stand out, lichen and stain shares, a spectrum of either rock, the share of stones by point count. All estimates in the row.
