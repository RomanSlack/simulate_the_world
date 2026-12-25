# Meadow grasses and sedges: measured table

Agent `sp-bluegrass-sedges`, 2026-12-25. Form in code: `layers/grass/src/forms/bluegrass_sedges.rs`.
Marks: **M** measured or stated by the source, **D** derived (sum shown), **E** estimate (my judgement).
The web pages were read through a page reader that quotes them; the three PDFs (Briggs, Manske, NRCS guide) were read as text and page images. "Extract" means a search result quoted it and the page itself refused to open: those values are a cross-check only, never the only support.

## Does the world hold Kentucky bluegrass?

No. ADR 0004 asks for native plants of about 1800 to 1840, [03-earth-data](../03-earth-data-salt-lake-valley.md) lists Kentucky bluegrass as excluded (contested native status), and the ecology layer allows no introduced species. The sources agree and keep the doubt: [FEIS](https://research.fs.usda.gov/feis/species-reviews/poapra) "generally considered to be nonnative", some botanists hold remote mountain meadows for native; [USU](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/kentucky-bluegrass) introduced from Europe, native in Utah debated. It gets no entry. Measured values, should that change: leaf height ungrazed 17 cm (mixed prairie) and 25 cm (tall prairie) in June, 12 and 21 cm at the end of August; stalk 51 to 52 cm; blade 0.9 to 3.6 mm wide, 1 to 15 cm long; 42 % of the leaves dry in late June on dry ground (**M**, [Manske 2018, NDSU](https://www.ndsu.edu/agriculture/sites/default/files/2022-10/28.%202018%20Annual%20Report%20Drec%201173_Kentucky_Bluegrass.pdf)). Leaf 0.095 / 0.130 / 0.053 (**M**, measured-optics.md).

What stands in the meadows instead, from `layers/ecology/data/composition.csv`, community 11450 (mesic meadow), share of production: slender wheatgrass 12.9 % (ELTRT + AGTR + ELTR7), bluebunch 14.8 %, sedges 8.3 %, mountain brome 1.8 % (**D**, sums of rows). In wet ground: water sedge above all, with few-flowered spikerush, beaked sedge, tufted hairgrass on the drier rim ([Briggs and MacMahon 1983](https://archive.org/download/biostor-238839/biostor-238839.pdf), Uinta Mountains, Utah, 3,073 to 3,768 m).

## The closed sward: what the eye sees first

| Quantity | Value | Mark | Source |
|---|---|---|---|
| Water sedge stems per m^2, pure stands SE-2 / SE-3, 3,260 m | 15 Jul 770 / 900; 5 Aug 890 / 1,000; 2 Sep 850 / 970; 3 Oct 590 / 640 | M, read off fig. 4, about +-20 | Briggs 1983 |
| Same, still-water stands | 285 to 810 | D, exp of ln(density) 5.65 to 6.7 read off fig. 5 | Briggs 1983 |
| Water sedge culms, Lake St. Francis, Quebec | 505 per m^2 | M | [FEIS](https://research.fs.usda.gov/feis/species-reviews/caraqu) |
| Leaves per water sedge shoot | 4 to 5 new a year | M | FEIS |
| Leaves per m^2 | 3,100 to 4,500 | D, 770 x 4 to 1,000 x 4.5 | |
| Peak standing crop, water sedge sites | 83 to 264 g/m^2, with marsh marigold in moving water 360 | M | Briggs 1983, table 1 |
| Specific leaf area, water sedge | 12.48 mm^2/mg | M, Czech plants | [FloraVeg.eu](https://floraveg.eu/factsheet/default/109122) |
| Leaf area index | 1.0 to 4.5, SE-2 and SE-3 3.1 | D, crop x 0.01248 (upper bound: stems counted as leaf) | |
| Share of shoots that flower | 6 to 9 % | M | FEIS |
| Beaked sedge shoots per m^2 | not found opened; C. rostrata, Finnish fen, 270 to 366 | extract | |
| Nebraska sedge shoots per m^2 | not found (transplants, first season: 98) | extract | |
| Beaked sedge share of a pure stand | over 90 % of vegetation, up to 95 % of cover | M | [FEIS](https://research.fs.usda.gov/feis/species-reviews/carspp2) |
| Clone patches | sharp edges, one or two species each, about 3 to 20 m across | M words, D sizes from the scale bars of fig. 1 | Briggs 1983 |

## Species

| | water sedge CAAQ | beaked sedge CAUT | Nebraska sedge CANE2 | Geyer's sedge CAGE2 | tufted hairgrass DECE | slender wheatgrass ELTR7 |
|---|---|---|---|---|---|---|
| Stem height | 30 to 100 cm [a]; Idaho mean 55, 35 to 68 [b] | 50 to 100 [c]; 30 to 122 [d] | 8 to 80 [e]; 20 to 91 [f]; to 90 on saturated soil [g] | 10 to 35 [h]; plant 15 to 50 [i] | 30 to 100 [j]; 20 to 120 [k] | 30 to 100 [l]; 30 to 76 [m] |
| Blade width, mm | 2 to 6 [a]; 2 to 7 [b] | 4 to 10 [c]; to 12.7 [d] | 3 to 10 [e]; to 12 [g] | 1 to 2 [h]; 1 to 3.5 [i] | 1.5 to 3 [j]; 1 to 4 [k] | 3 to 8 [l]; 6 to 13 [n] |
| Blade length, cm | not found | 20 to 61 [d] | not found; longer or shorter than the stem [g] | not found; equals or passes the culms (extract) | 13 to 20 [o]; 2 to 33 [k] | 8 to 33 [n] |
| Leaves per shoot | 4 to 5 [b] | 4 to 10 [d] | not found, E 4 | 2 to 3 per culm [i] | not found | not found |
| Heads | 3 to 10 spikes 12 to 60 mm, top 1 to 3 male [a] | 4 to 8 spikes, female 20 to 100 mm, top 1 to 3 male [c]; head 15 to 45 cm [p] | 3 to 6 spikes, female 10 to 50 mm, top 1 to 2 male [e] | one spike 10 to 35 mm, 1 to 3 fruits [h] | open panicle 8 to 25 cm [j], 10 to 20 [o] | spike 5 to 20 cm [l] |
| Head colour | scales brown, pale midstripe; fruits green to tan [a] | yellowish green, then reddish purple or straw [d]; scales brown, smaller than the fruit [c] | scales dark brown, pale midstripe [e]; purple to brownish black [f] | scales light brown [h] | purplish, tips straw or silvery [j]; dark brown to black [o] | green to violet-tinged [m] |
| Leaf colour | no source, E slightly blue-green | yellowish green [c] | bluish [f][g] | no source, evergreen | no source | no source |
| Growth | rhizomes, stems often tufted [a] | rhizomes | rhizomes, loose to dense tufts [f] | dense tufts on short rhizomes [h] | dense tussocks | bunchgrass |
| Water | from 39 cm above ground to 80 cm below [b]; at least 10 cm all year at HF-1; 30 cm in spring and 10 cm in autumn at AQ (Briggs) | most often 1 to 19 cm above the soil; to 45 cm deep [p] | saturated; 3 months under water; water table within 1 m [g] | dry forest floor and meadow | rim of the wet meadow (Briggs map) | open dry to mesic |
| Elevation in Utah | 1,370 to 3,470 m [b] | 1,830 to 3,200 m [p] | valleys to the spruce-fir zone [f] | 1,830 to 3,290 m [i] | 1,370 to 3,810 m [k] | 1,830 to 4,115 m [m] |
| Flowering | June to August, Uintas [b] | July to September [p] | June to August, seed August to September [g] | mostly May and June [i] | June to September; seed August and September [k][o] | July and August; seed August to September [n] |

All values in this table are **M** unless marked. [a] [Montana Field Guide, water sedge](https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PMCYP030V0) [b] [FEIS caraqu](https://research.fs.usda.gov/feis/species-reviews/caraqu) [c] [MFG beaked sedge](http://fieldguide.mt.gov/?elcode=PMCYP03H90) [d] [USU beaked sedge](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/beaked-sedge) [e] [MFG Nebraska sedge](https://fieldguide.mt.gov/detail_pmcyp03940.aspx) [f] [USU Nebraska sedge](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/nebraska-sedge) [g] [NRCS plant guide](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_cane2.pdf) [h] [MFG Geyer's sedge](https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PMCYP03540) [i] [FEIS cargey](https://research.fs.usda.gov/feis/species-reviews/cargey) [j] [MFG tufted hairgrass](https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PMPOA220H0) [k] [FEIS desces](https://research.fs.usda.gov/feis/species-reviews/desces) [l] [MFG slender wheatgrass](https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PMPOA2H0Q0) [m] [USU slender wheatgrass](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/slender-wheatgrass) [n] [FEIS elytra](https://research.fs.usda.gov/feis/species-reviews/elytra) [o] [USU tufted hairgrass](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/tufted-hairgrass) [p] [FEIS carspp2](https://research.fs.usda.gov/feis/species-reviews/carspp2)

Tufted hairgrass covers up to 44 % in nearly pure alpine stands (**M**, FEIS). Tussock diameter and tussocks per m^2: not found.

## The year

| | value | mark |
|---|---|---|
| Standing crop of water sedge as a share of its peak, 3,260 m | 15 Jul 0.57, 5 Aug 0.80, 2 Sep 1.00, 3 Oct 0.90 | D: means of the two curves of fig. 3 (140, 198, 248, 222 g/m^2) |
| Height by month | the same curve | E: height taken as proportional to crop; 0.10 at snowmelt on 10 June, 0.60 at the end of October |
| Green until | early September, 3,260 m | M, Briggs |
| Tufted hairgrass starts to colour | about 15 September | M, FEIS, one year (1968) |
| Beaked sedge | green into autumn, brown before winter (USU); some brown leaves turn green again in spring (FEIS) | M |
| Half cured, nearly all cured | 25 September, 15 October at 3,260 m | E |
| Geyer's sedge | green all winter, above all under snow | M, FEIS |
| Moving dates by elevation | spring 3.3 days per 100 m (Hopkins, as in stw-flowers); autumn half that, the other way | E for autumn |

`pheno` in the `Extra` entries is at 1,400 m as the shared type asks. These plants hardly grow there, so those days are **E**; use `height_share` and `cured_share`.

## Colour (one leaf, linear Rec.709)

No spectrum of any of these six plants was found, so every green is **E** from the nearest measured row of [measured-optics.md](../measured-optics.md): water sedge 0.092 / 0.122 / 0.060 (between wet-meadow grass and cattail), beaked 0.108 / 0.138 / 0.046 (wet-meadow grass 0.111 / 0.147 / 0.056, pulled towards the yellow of cottongrass), Nebraska 0.095 / 0.125 / 0.080 (blue share 0.64 of green, between cattail 0.52 and blue spruce 0.81), Geyer's unchanged (cottongrass 0.088 / 0.104 / 0.036), hairgrass = fescue, slender wheatgrass = bluegrass. Tawny autumn = clean cured grass 0.295 / 0.201 / 0.100 (**M** for grasses). Transmittance 0.06: between cottongrass sedge 0.031 and wet-meadow grass 0.106 (**E**). Spikes alone (**E**): Nebraska 0.075 / 0.060 / 0.036, water 0.100 / 0.078 / 0.042, beaked 0.160 / 0.165 / 0.060.

## What the engine draws today (base 40c8a450)

| | today | measured | verdict |
|---|---|---|---|
| Wet sedge, `wetland/src/plants.rs`, `SEDGES` 15 tufts x 9 to 11 blades | about 150 blades per m^2, leaf area index 0.3 | 3,100 to 4,500 leaves, 3.1 | ten times too thin |
| Its blade | half width 2.4 mm = 4.8 mm, height 0.62 m | 2 to 12 mm; 30 to 100 cm | good |
| `montane riparian and aspen understory`, 26 clumps per m^2 | 13 Geyer's sedge tufts = 620 leaves = about 250 shoots per m^2; leaf area index 0.9 with the brome | Geyer's sedge density not found, cover 10 to 60 % (extract) | plausible under aspen; a wet meadow needs 770 to 1,000 shoots |
| CAGE2 leaf 0.29 m, blade 2.6 mm | mean leaf 0.23 m | plant 15 to 50 cm, 1 to 3.5 mm | good |
| CAGE2 culm 0.38 m, 16 per 48 leaves | mean 0.34 m, every shoot flowers; head 5 cm | 10 to 35 cm, spike 1 to 3.5 cm | too tall, too many |
| BRMA4 blade 8 mm, culm 0.75 m | | 6 to 12 mm, 50 to 100 cm, panicle to 10 cm ([MFG](https://fieldguide.mt.gov/speciesDetail.aspx?elcode=PMPOA150A0)) | good, but the head is an open panicle, not a spike |
| Mesic meadow (BpS 11450) | steppe profile: bluebunch, Sandberg bluegrass, ricegrass, needle-and-thread, half cured | slender wheatgrass, bluebunch, sedges | wrong plants |
| Heads above 2,700 m | mixed 79 % with leaf green (`green_delay`) | sedge spikes are dark from June to August | wrong for sedges |

## Wiring (for col-herbs)

`layers/grass/src/species.rs`:

```rust
// SPECIES: replace CAGE2, append the others
bluegrass_sedges::CAGE2, bluegrass_sedges::CAAQ, bluegrass_sedges::CAUT, bluegrass_sedges::CANE2, bluegrass_sedges::DECE, bluegrass_sedges::ELTR7,
// PROFILES: two new ones (counts from production shares / leaf area per tuft)
Profile { name: "wet sedge meadow and lake edge", slots: [("CAAQ", 0.45), ("CAUT", 0.25), ("DECE", 0.20), ("CANE2", 0.10)], density: 28.0, ground: [0.10, 0.078, 0.050], fill: 0.45 },
Profile { name: "mesic mountain meadow", slots: [("ELTR7", 0.47), ("CAGE2", 0.33), ("PSSP6", 0.16), ("BRMA4", 0.04)], density: 40.0, ground: [0.12, 0.092, 0.057], fill: 0.22 },
// community_profile, before the "riparian" and "meadow" branches:
//   "rocky mountain ... montane riparian" -> wet sedge meadow (aspen forest stays on profile 4)
//   "mesic meadow" -> mesic mountain meadow
```

- The type `Species` of `forms/spec.rs` is a copy of the engine's, so the constants need the engine's type or a field by field copy.
- `ground` and `fill` are **E**; compute `fill` from the leaves with your silhouette code.
- Pick the slot of the wet profile per clone, not per clump: `patch()` (integers only) shows how. Without that, blue-green and yellow-green mix into one grey green.
- Where `cured_share < 0`, leave out the `green_delay` mix of the head, and in autumn start the curing from 0, not from the negative number, or sedges never turn tawny.
- `SPIKE` holds the colour of the spikes alone; `head` is the mean of green culm and spikes, for one colour over both.
- Cost: 28 tufts x about 100 leaves = 2,800 leaves per m^2 against about 1,100 today on that ground. Not timed.
- Wetland lane: `SEDGES` 15 to 30 with 100 leaves each is the true sward. If that costs too much, keep the instances and draw the missing leaves as wider far blades plus a dark sward floor; the thing to match is `cover` (0.55 to 0.65 from above) and leaf area index 3.
