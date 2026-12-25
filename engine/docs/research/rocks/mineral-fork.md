# Mineral Fork Formation (Precambrian tillite)

Lane `rock-mineral-fork`, 2026-12-25. Form: `layers/geology/src/forms/mineral_fork.rs`. Marks: **measured** (a source or our own data gives it), **derived** (the sum is shown), **estimate** (judgement).

In one line: a black sandstone that weathers dark reddish brown, full of rounded pale stones that do not touch one another, most of them 3 to 15 cm long. The satellite sees it only about 10 % darker than the quartzite beside it: the stones and the brown rind lift it. "Black" is the fresh break.

## Sources opened

- **[B]** Bryant 1990, USGS map I-1944 (Salt Lake City 30' x 60'), unit text and polygons through [Macrostrat](https://macrostrat.org/api/v2/geologic_units/map?lat=40.612&lng=-111.685&format=json) (source 251, vector tiles at zoom 12).
- **[C]** [Condie 1967](https://sio-gtc.s3.amazonaws.com/references/Condie_GSABull_67.pdf), GSA Bulletin 78: point counts in three units at Mineral Fork (table 8, columns 6 to 8), sizes, matrix, bed forms.
- **[L]** [Link and Christie-Blick 2011](https://www.ldeo.columbia.edu/~ncb/Selected_Articles_all_files/27_GSLondonMem36.425.pdf), Geological Society Memoir 36, chapter 38: 22 clast counts by Christie-Blick 1983 as quoted there.
- **[O]** [Baker 1964](https://pubs.usgs.gov/gq/0241/report.pdf), USGS GQ-241 (Orem): the same unit at Rock Canyon, about 38 km south.
- **[Y]** [BYU field stop](https://geology.byu.edu/stop-2-water-tank): "olive brown", dolomite and quartzite stones, Rock Canyon.
- **[S]** our own data: June satellite albedo (`terrain/albedo/v4-june`), rock field v21q and height pages v4, sampled inside the polygons of [B].

Not opened (refused or behind a check): USGS Geolex, Varney's 1972 thesis, Christie-Blick 1983, Ojakangas and Matsch 1980. A search result quoted 70 to 75 % diamictite from Geolex; it is used below only as an estimate.

## Where it is

| Quantity | Value | Mark, source |
|---|---|---|
| Mapped outcrop, 40.55 to 40.71 N, 111.80 to 111.60 W | 6.5 km2 | measured [B], polygon area |
| Main body: Mineral Fork and the ridge west of it, south side of Big Cottonwood Canyon | 40.599 to 40.628 N, 111.704 to 111.668 W, 4.2 km2 | measured [B] |
| Ridge toward Mount Superior | 40.588 to 40.602 N, 111.674 to 111.656 W, 0.85 km2 | measured [B] |
| North side of Big Cottonwood Canyon | 40.630 to 40.648 N, 111.722 to 111.694 W, 0.5 km2 | measured [B] |
| South of Little Cottonwood Creek, thin strips | 40.559 to 40.581 N, 111.654 to 111.621 W | measured [B] |
| Mill Creek Canyon | none mapped: the northernmost point is 40.6479 N | measured [B]; the brief expected some |
| Mount Olympus | none; the nearest outcrop is about 4.5 km east-southeast of the summit | derived from [B] |
| Height of the outline, lowest / 5 % / median / 95 % / highest | 1,975 / 2,165 / 2,780 / 3,190 / 3,350 m | measured [B] + [S] |
| Bare rock share inside the outline (engine field) | mean 0.12; over 0.6 in 8 % of cells | measured [S], 6,063 level-18 cells |
| Thickness | up to 800 m [L]; about 1,000 m [B] | measured |

Map symbols: [B] names it "Mineral Fork Tillite". **The state map (SGMC) cannot tell it from its neighbours**: it lies in one Precambrian polygon, "arenite", with the Big Cottonwood and Mutual formations. The I-1944 polygons can.

## Colour

Linear Rec.709. Satellite bands go through the matrix in `measured-optics.md`.

| Quantity | Value | Mark, source |
|---|---|---|
| Fresh matrix | "black" [B], "black to greenish-black" [C], "gray to brown" [O]; 0.050 / 0.053 / 0.048 | words measured, numbers estimate (Munsell value about 2.5) |
| Weathered matrix | "reddish-brown-weathering" [B], "weathers dark brown to black" [O]; 0.085 / 0.060 / 0.042 | words measured, numbers derived, see below |
| Iron-stained | 0.120 / 0.066 / 0.036 | estimate |
| Rock of the outcrop from orbit | 0.133 / 0.100 / 0.057 | measured [S]: fit of June albedo against rock share, 1,154 cells, taken to share 1 |
| Same fit, Big Cottonwood quartzite | 0.147 / 0.112 / 0.063 | measured [S] |
| Same fit, Big Cottonwood shale; Mutual | 0.130 / 0.098 / 0.055; 0.116 / 0.090 / 0.050 | measured [S] |
| **Ratio to the quartzite beside it** | **0.91 / 0.89 / 0.91** | derived |
| Quartzite stones | 0.241 / 0.198 / 0.138 | engine end member through the matrix; "white to brown" [O] |
| Granite, gneiss, pegmatite stones | 0.197 / 0.163 / 0.105 | engine end member through the matrix |
| Dolomite and limestone stones | 0.268 / 0.246 / 0.217 | laboratory (`rock_limestone_grey`); "light-gray-weathering dark-gray dolomite" [O] |

Weathered matrix: chosen so that matrix, stones, stain and lichen together give the orbit value. The row's mean is 0.133 / 0.103 / 0.070: red and green agree within 4 %. Blue is 23 % higher on purpose, because the 30 m cells hold dry grass and soil, which pull blue down (the same bias is logged for the quartzite in the geology README).

**Open question for whoever sets the unit colours.** The engine's quartzite end member is 0.241, but the plain fit here gives 0.147 for the quartzite next to the tillite. The engine value holds a shade correction that this fit does not. If the tillite goes in at 0.133 beside quartzite at 0.241, the contrast is 0.55, while the satellite measures 0.9. The ratio is the safer number. Either the quartzite of Big Cottonwood is too bright, or this row needs the same correction.

## Stones

| Quantity | Value | Mark, source |
|---|---|---|
| Stones over 2 mm, volume = area share | 44, 57, 28 %; mean 43 | measured [C], 2,500 to 5,000 points per unit |
| Stones over 3 cm | 20 to 40 % | measured [C] |
| Length | "a large majority 3 to 15 cm", "a few over 2 m" | measured [C]; up to 1.2 m at Rock Canyon [O] |
| Size law | number over length falls as length^-2.9 | estimate: tills have fractal dimension about 2.9 (search abstract of Hooke and Iverson 1995, not opened); it reproduces both lines above; cut back over 30 cm so that stones over 2 m stay rare |
| Quartzite, share of the rock | 21, 11, 10 % | measured [C] |
| Granite, gneiss, pegmatite | 19, 8, 16 % | measured [C] |
| Carbonate | 1, trace, 1 %; 11 % at Rock Canyon | measured [C] |
| Dark sandstone of the formation itself, bent and torn pieces | 3, 38, 1 % | measured [C]; 0.5 mm to 10 cm long |
| Sedimentary stones, by number over 1 cm | 94 % (mean of 22 counts) | measured [L] |
| Shape | rounded to well rounded; wedges and slabs not found; a few with a flat face | measured [C], [L]; axis ratios 0.82 to 1 and 0.65 to 0.95, 12 % faceted: estimate |
| Contact | stones over 3 cm "typically do not touch", spread at random | measured [C] |

**The sources disagree on granite, and the brief's "granite boulders" needs care.** [C] finds granite about as common as quartzite by volume; [L] and [B] put it last, behind quartzite and carbonate. Both hold if granite is rare among small stones and common among large ones, and [C] says so in words: small fragments are mostly quartzite and dark sandstone, large ones quartzite and plutonic. The form does this: granite is 4 % of stones under 2 cm and half of those over 30 cm. Result: 5 % of stones by number, 10 % of the rock by volume. Carbonate is set to 3.3 % of the rock, between [C] at Mineral Fork and Rock Canyon: estimate.

## Beds, joints, weathering

| Quantity | Value | Mark, source |
|---|---|---|
| Tillite units | 1 to 7 m thick, 3 m on average; lenses followed up to 75 m | measured [C] |
| Lower part | massive, up to hundreds of metres with hardly a bed | measured [L] (facies, several formations) |
| Beds between | graded dark sandstone, a few mm to 1 m; black shale, dark grey quartzite, conglomerate | measured [B], [C] |
| Share of tillite | 72 % | estimate; sandstone 14, shale 10, quartzite 3, conglomerate 1: estimate |
| Dip | 14 to 33 degrees, every way; no single value | derived: planes through the contacts of [B] on our heights, 10 fits; they lie 2 to 92 m off their planes, because the base is an old eroded surface |
| Cleavage | "un-sheared rock" in Big Cottonwood Canyon; mildly sheared to schistose at Rock Canyon | measured [O] |
| Joint spacing, attitude, opening | 0.6 / 1.5 / 4 m and 0.8 / 2 / 5 m, steep, along the engine's two regional sets | **not found**, estimate |
| Fallen blocks | 0.25 / 0.7 / 2 m, rounded edges | **not found**, estimate; talus also holds freed round stones |
| Ledges, how far stones stand out | quartzite 12 % of its length, granite 7 %, carbonate 3 % hollow, at most 10 cm | **not found**, estimate |
| Roughness of a face over 1 m | 1.0 / 2.2 / 4.5 cm RMS; the stones alone make 0.6 cm | estimate; the 0.6 cm follows from the line above |
| Stain, dark lichen, green lichen, fresh | 15, 12, 3, 3 % | estimate |

## What a person sees that the engine does not draw

- At 500 m: brown-black ledges with soft edges, beside sharp pale quartzite. The engine draws tan quartzite with quartzite joints.
- At 5 m: pale round stones from gravel to boulder in a dark ground, about one stone over 30 cm per 2 m2 of face. The engine draws none.

## The form

- `FORMATION`: the collector's row. `clasts` holds the pale stones only (29 % of the face); the dark pieces count as matrix.
- `clast(class, lattice, cell, seed)`: the stone of one integer cell. Ten size classes, two lattices each. A stone lies wholly inside its cell, so a point costs one lookup per lattice. Existence and kind are integer comparisons.
- `at(point, seed, classes)`, `depth`, `relief`: the stone at a point (ECEF, 2^-12 m), larger stones first, with a thin rim of matrix so that stones do not touch.
- `colour(point, seed, footprint)`, `ground_rgb(classes)`: classes smaller than the footprint go into the ground colour, so the mean is the same at every footprint.
- `bed(height, patch, seed)`: tillite or one of the beds between.

Known fault: a small stone cut by a larger one shows as a crescent beside it.

## Tests (pod, `rustc --test`)

Shares per class, kinds, number over 1 cm, sizes, stones inside their cells, bed shares, and the far mean against the near mean at five footprints. Class shares come out 0 to 3 % above the table: the two lattices of a class avoid each other a little. See the hand-over note for the run.

## Wiring

1. `lib.rs`: `#[path = "forms/mineral_fork.rs"] pub mod mineral_fork;`, and in the file replace the first line by the crate's `formation` module.
2. The unit needs its own polygon mask: neither lithology class nor SGMC names it. Mean colour of the rock in the far view: `FORMATION.mean_rgb()`.
3. Shader: cell indices are `floor(ECEF * 4096 / (12288 >> class))` and fit i32 for all classes; the ECEF position in 2^-12 m does not, so take the cell from the camera's cell plus the offset. Draw only classes with `class_min >= footprint` (4 to 6 lookups at 10 to 30 cm).
