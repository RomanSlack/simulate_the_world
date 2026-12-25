# Cheatgrass, and the native annual that grew in its place

Species agent `sp-cheatgrass`, 2026-12-25. Collector: `col-herbs`.

**measured**: the source gives the value. **derived**: the sum is shown. **estimate**: judgement.
Reflectance is linear Rec.709. Sources were opened, with three exceptions: ids from
`measured-optics.md` are quoted from that file, the Bates and Davies text is the author copy (not the DOI
page), and the Commons photo is our local copy with its manifest.

## Is cheatgrass in this world? No.

| Evidence | What it says |
|---|---|
| [ADR 0004](../../decisions/0004-baseline-epoch.md) (Proposed, the working baseline) | Native plant communities of about 1800 to 1840 |
| [Research 03, exclusion list](../03-earth-data-salt-lake-valley.md) | "introduced species: cheatgrass, ..." is the first entry |
| [Valley View goal](../../goals/valley-view.md) (owner, 2026-12-11) | "Native bunchgrass ..., not today's cheatgrass" |
| [Ecology README](../../../layers/ecology/README.md), point 5 | Only natives; `ecology/introduced_species_count` must be 0 |
| `layers/ecology/data/species.csv` | BRTE introduced; VUOC (sixweeks fescue) and POSE native |
| [USDA plant guide](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_brte.pdf) | Reached the West in the late 1800s, dominant by the 1930s |

So no cheatgrass form is delivered. The table below is for judging photos.

## Cheatgrass (*Bromus tectorum*): for judging photos only

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Height | 10 to 60 cm; single stems of 2.5 to 10 cm in very dense or dry stands, 50 to 75 cm where rich | measured | [USDA guide](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/pg_brte.pdf), [FEIS](https://research.fs.usda.gov/feis/species-reviews/brotec) |
| Density | 3 to 15,000 plants/m2, about 6,450 on average | measured | FEIS |
| Stems per m2 | 800 (sparse stand) to 3,700 (dense stand) | measured (Hulbert 1955) | cited in [Beck, CSU review](https://api.mountainscholar.org/server/api/core/bitstreams/ca4b0b40-7fed-499e-856e-64da29207e57/content) |
| Stems per plant | 1.9 at 1,970 plants/m2, 13.3 at 60 plants/m2 | measured (Hulbert 1955) | same |
| Dry mass | 400 to 600 g/m2, nearly constant from 50 to 2,000 plants/m2 | measured (Hulbert 1955) | same |
| Leaf | flat, 2 to 5 mm wide, up to 20 cm long, soft hairs | measured | USDA guide |
| Head | open, drooping panicle, 5 to 20 cm; spikelets 2 to 4 cm with awns | measured | FEIS |
| Awn | 7 to 18 mm | measured | USDA guide |
| Colour order | green, dull red-purple, tan-straw | measured | USDA guide |
| Dry (straw) | about 5 June at 600 to 1,200 m (SW Idaho), about 30 June at 1,370 to 1,830 m (SE Idaho) | measured | FEIS (prints "60" m for 2,000 ft, a typing error) |
| Delay with height | 25 days / 686 m = 1 day per 27.4 m | derived | band centres 914 m and 1,600 m of the row above |
| Straw near Salt Lake | 19 June at 1,310 m, 24 June at 1,450 m, 30 June at 1,600 m | derived | 5 June + (z - 914) / 27.4 days; latitude ignored, so real dates may be earlier |
| Length of the purple stage | 14 days on average, 8 to 23 (moisture 100% to 30%) | measured, Montana | FEIS |
| Purple near Salt Lake | about 5 to 19 June at 1,310 m, 10 to 24 June at 1,450 m | derived | two rows above |
| Purple seen | red-purple sheets on [Ensign Peak, 8 June 2024](https://commons.wikimedia.org/wiki/File:Ensign_Peak_-_Salt_Lake_City,_Utah_-_8_June_2024.jpg) | seen in the photo; species judged by colour and habit | `refs/valley-view/herb/h050.jpg` |
| Cured reflectance | 0.132 / 0.090 / 0.057 | measured, n = 2 | `cured_cheatgrass`, [measured-optics](../measured-optics.md) |
| Purple reflectance | not found | | |

**The brief said purple in May and straw by mid June.** The dates above put both one to two weeks
later on the benches. The photo is purple on 8 June 2024 at roughly 1,500 m (height from memory), so not
straw yet, but a few days ahead of the derived dates. One photo, one year: treat all as +-10 days.

**How to know it in a photo.** On that slope (jpeg made linear, so ratios only) the reddest fifth
of the vegetation has R/G 1.32 and B/G 0.76; the greenest 29% has R/G 0.88 and B/G 0.63.
Clean cured grass has R/G 1.47 but B/G 0.50. High B/G with high R/G is the purple stage, not straw.
Rules for critics:

- Do not match these from May to July: even red-purple sheets, or a smooth, gapless tan pelt.
- Rock, oak and sagebrush in the same photos stay valid references.
- Today's plots in the region carry a median 44% introduced cover (ecology `manifest.json`), so hill
  colour from satellites and photos is partly cheatgrass.

## What grew there: the native ground layer

Nothing native made a continuous annual cover. Between bunchgrasses stood small Sandberg bluegrass
tufts, forbs, crust, bare soil and a few annuals. Best analogue found: 18 intact Wyoming big sagebrush
sites in southeast Oregon, 10-year means ([Bates and Davies 2019](https://doi.org/10.1016/j.rama.2018.07.015),
read from the [author copy](https://fwcs.oregonstate.edu/sites/agscid7/files/eoarc/attachments/955_characteristics_of_intact_wyoming_big_sagebrush_associations_in_southeastern_oregon.pdf)).
Bluebunch association, read off Figures 2 to 4, about +-0.5:

| | Plants per m2 | Canopy cover | Engine steppe profile today |
|---|---|---|---|
| Sandberg bluegrass (POSE) | 29 | 6.3% | 8.1 per m2 (0.35 x 23) |
| Large bunchgrasses | 8.0 (bluebunch 5.5) | 13% | 15 per m2 (bluebunch 9.2) |
| Perennial forbs | 17.5 | 5.5% | `flowers` layer, not compared |
| All herbs | - | 26% | near-continuous (owner's choice) |
| Small tufts per large bunch | 3.6 | - | **0.54** |

Limits: Oregon, not the Wasatch, and probably drier than the Salt Lake benches. The ratio of small to
large tufts carries over better than the totals (estimate).

**Sandberg bluegrass belongs to `sp-bluebunch`** (agreed by note). Its measurements from this search:

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Leaf | 2.5 to 7.6 cm, fine, mostly rolled (engine `leaf_m` 0.10) | measured, Utah | [USU](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/sandberg-bluegrass.php) |
| Height, panicle | commonly not over 30 cm; up to 10 cm, often purplish before maturity | measured, Utah | USU |
| Crown radius | 2.6 cm (engine 6 cm) | derived: 0.063 / 29 = 21.7 cm2 | Bates and Davies |
| Dates at 1,676 m | growth 30 Mar, heads out 15 May, drying from 23 May, seed ripe 26 Jun, dried 9 Jul | measured, Idaho 1941-47 | [FEIS](https://research.fs.usda.gov/feis/species-reviews/poasec) |

## Sixweeks fescue (*Vulpia octoflora*, VUOC): the form delivered here

FEIS: before the 1890s it was "among the most important" early annuals after sagebrush fires, rising
for a few years until the bunchgrasses recovered.

| Quantity | Value | Kind | Source |
|---|---|---|---|
| Height | 3 to 12 inches (76 to 305 mm), 24 in wet years; species range 8 to 59 cm | measured | [USU](https://extension.usu.edu/rangeplants/grasses-and-grasslikes/sixweeks-fescue), [FEIS](https://research.fs.usda.gov/feis/species-reviews/vuloct) |
| Mean height in the form | 162 mm | estimate inside the range | |
| Stems | solitary or in small tufts | measured | FEIS, USU |
| Stems in the form | 1 to 5, mean 2.1 | estimate | |
| Leaf | 1 to 2 mm wide, 2 to 10 cm long, on the stem | measured | FEIS |
| Panicle | narrow, 25 to 102 mm, branches pressed to the stem | measured | USU |
| Lean | 0 to 20 degrees (erect to decumbent in FEIS) | estimate | |
| Elevation in Utah | 760 to 1,980 m | measured | USU (FEIS prints 5,510 ft and 2,290 m, which disagree) |
| Cover | under 5% in most communities; 2% on untilled bluebunch and bluegrass ground at Clarkston, WA | measured | FEIS |
| Density elsewhere | 0.5 to 10 per m2 (Nye County NV, 6 years); 121 to 123 (Arizona, open ground, unburned) | measured | FEIS |
| Share of native cover, region | 0.86% (Wyoming sagebrush), POSE 11.5% | measured, 116 AIM plots | ecology `composition.csv` |
| Cover in the world | 0.47% | derived: 0.0086 / 0.115 x 6.3% | |
| Mean density | 5 per m2 | derived: 0.47% / 9.4 cm2 crown | crown radius = height / 10 is an estimate |
| Patches | radius 0.6 to 1.3 m, about 36 per m2 in the middle, half the blocks empty | estimate | |
| Germination, flowering | autumn; May to June (Intermountain) | measured | FEIS |
| Drying | as Sandberg bluegrass: 23 May to 9 July at 1,676 m, 13 days earlier at 1,310 m | estimate (both root shallowly); shift derived above | |
| Green, cured, old | 0.085/0.107/0.046, 0.295/0.201/0.100, 0.153/0.115/0.078 | measured on relatives | `grass_fescue`, `cured_grass_clean`, `litter_grass_old` |
| Greying | from 8 August to 16 November at 1,676 m | estimate | |
| Own reflectance | not found | | |

**What it is worth to the eye: little.** At 0.5% cover it is thin pale stems in the gaps within a few
metres. It must not become a fill for bare ground. The larger gain is the bluegrass ratio above.

## Cheatgrass colour in the engine

`layers/grass/shaders/grass.slang` (swarm branch, `drift_tint`, line 801) turns the driest patches rust
red "for cheatgrass", up to 900 m away. That is an introduced plant in the native world.

- At full strength it takes straw from G/R 0.71 to 0.62. Cured cheatgrass itself measures 0.68, and so
  does clean cured grass, so the tint is redder than the plant it stands for (derived from the constants).
- With `PATCH_CURE` 1.8 half the ground gets some tint and 19% more than half of it (a port of the noise's
  distribution, 200,000 samples; not a render).
- `col-herbs` removed it in df45dfd6a. `swarm/grass` and `swarm/grass-b3` still had it at 00:10.

## Code and tests

`layers/grass/src/forms/sixweeks_fescue.rs`, with the collector's shared `spec.rs` (copied unchanged):
`VUOC`, `VUOC_EXTRA`, `tuft`, `mean_reflectance`, `cover`; and in more detail `plant` (stem by stem, in
patches), `stage`, `mean_colour`. The engine draws culms at 0.895 and leaves at 0.80 of the entry on
average, so `culm_m` 0.181 and `leaf_m` 0.056 stand for 162 and 45 mm.

Six tests pass on pod 3 (plain rustc, no crate build), clippy clean: sizes over 1,200 seeds; same address,
same plant; entry, tuft and lattice plants agree; 5.02 plants per m2 with 56% empty plots of 1.09 m2; near
cover 0.458% against far 0.467% (-2%); near and far colour equal on five dates. Four wrong values (taller
stems, twice the patches, a shifted tone, a short `culm_m`) each made the matching tests fail.

## Wiring (for `col-herbs`; not compiled in the crate, not rendered)

1. `pub mod sixweeks_fescue;` beside the other forms; add `VUOC` at the end of `SPECIES`.
2. Head type 5 (narrow dense panicle); if that is not cut yet, 1. Length and width are in `VUOC_EXTRA`.
3. All four slots of profiles 0 and 3 are taken, so do not replace a slot. In `place_cs`, beside the
   `sage` branch, let a candidate that is not `alive` carry VUOC where the profile is 0 or 3 and a patch
   test passes: a port of `patch_weight` with the shader's `hash4`. The hashes differ from the Rust ones,
   so the two agree in statistics, not plant by plant.
4. Keep it out of `grass.emergent`. The canopy needs no change: 0.5% cover.
