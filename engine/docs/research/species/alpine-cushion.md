# Moss campion, alpine avens, sedge turf above treeline: measured table

Agent `sp-alpine-cushion`, 2026-12-25. Form in code: `layers/flowers/src/forms/alpine_cushion.rs` (std only, tested).
Marks: **M** the source gives it, **D** derived (sum shown), **E** estimate (my judgement), **X** extract: a search result quoted it and the page itself refused to open, so it is a cross-check only.
Web pages were read through a page reader that quotes them; the two Utah papers were read as scanned text (OCR). Flora of North America, the USGS vegetation pages, NYBG, PubMed Central and EOL refused automated reading.

## What a visitor sees wrong today, worst first

1. **The turf is three to five times too tall.** `alpine_cover` (`layers/grass/src/lib.rs`) gives the alpine zone profile 4, "montane riparian and aspen understory": Geyer's sedge with 29 cm leaves and 38 cm culms, mountain brome with 75 cm culms. Turf sedges above treeline are 5 to 20 cm tall.
2. **No autumn and no spring.** The turf colour in `alpine.slang` has no day in it (only snow depends on the day). Avens meadows turn deep red in late summer, sedge turf turns tan. Moss campion stays green.
3. **The commonest alpine plants are missing.** The flowers layer fills its habitat `Alpine` with columbine, paintbrush, lupine and penstemon, 42 to 50 cm tall. Alpine avens dominates the Uinta alpine and grows on quartzite above Alta (X); it is 3 to 18 cm tall on tundra, yellow. No pink cushion exists anywhere.
4. **Cushions of the wrong size in the wrong place.** The shader fills all turf with "cushions" of 1 m, 25 cm and 6 cm. No source shows a 1 m cushion plant: campion is 5 to 51 cm, the largest known 61 cm. Turf is a sward of small tufts, and cushion plants dominate windswept stony ridges (Taye), not every meadow.
5. The shader's flower colours (yellow, white, blue, orange red) have no pink. Its flowers bloom on every snow-free day of the year.

What is already right: midsummer turf colour, dry 0.128 / 0.112 / 0.052 and lush 0.076 / 0.098 / 0.039, brackets the 0.115 / 0.117 / 0.055 derived below. Bare soil between plants and more plants where the July albedo is dark agree with the Uinta plots.

## Species

| | moss campion SIAC | alpine avens GERO2 | blackroot sedge CAEL3 (with *Kobresia myosuroides*) |
|---|---|---|---|
| Growth | dense cushion, one taproot | dense mats, "huge colonies" [c][d] | dense tufts, no creeping rhizome (X [h]) |
| Width | 2 to 10 in = 5 to 25 cm [a]; 6 to 20 in = 15 to 51 cm [b]; largest known 2 ft, 350 years [e] **M** | mats; single plant not found | tuft: not found |
| Height | 1 to 3 in = 2.5 to 7.6 cm [a]; 2 to 3 in [f] **M** | stems 1 to 7 in = 2.5 to 18 cm [c]; 6 to 12 in, shorter highest up [g] **M** | culms 15 cm, about equal to the leaves (X [h]); 5 to 22 cm (X); Kobresia 5 to 20, rarely 35 (X), up to 14 in [i] **M** |
| Leaves | 4 to 10 mm x 1.5 mm [b]; 4 to 15 mm [j] **M** | below treeline 4 to 8 in, on tundra "barely an inch or two" = 2.5 to 5 cm [c]; up to 26 leaflets [g] **M** | blades 0.5 mm wide (X [h]); 3 to 18 cm long (X) |
| Leaf look | bright green, glossy, stiff [a][i2] **M** | dark green, fernlike [d] **M** | bright green (X [h]) |
| Flowers | 6 to 12 mm wide [e], 12 mm [b], single, stalk under 2.5 cm; "dot the bright-green mat in profusion" [i2] **M** | 1 to 4 per stem [d], 5 petals about 1/3 in = 8 mm [c]; so 20 mm wide **D** (2 x 8 + 4 mm centre) | one small brown spike |
| Flower colour | pink to lavender, rarely white [b] **M** | bright shiny yellow, maroon buds [c] **M** | |
| Season | June to August [b][f] **M** | June to August [g], June to September [d] **M** | June to August [k][i] **M** |
| Autumn | evergreen, dead leaves stay for years [f] **M** | "warm, shiny maroon", "blanketing many acres" [c]; deep red in late summer [l]; the meadows look red near the end of the season [m] **M** | no source; tan **E** |
| Growth rate | 10 in in about 20 years [a]; peak 2 to 3 cm a year, Front Range (X, Benedict 1989) | | |
| Elevation | New Mexico 2,990 to 3,870 m [b] **M** | Colorado 3,050 to 4,360 m [d]; Tushar Mountains, Utah, to 3,700 m, common [n] **M** | Tushar, to about 3,700 m, common [n] **M** (OCR) |

[a] [Schneider, Silene](https://wildflowersearch.org/schneider/Silene%20acaulis.html) [b] [NPSNM](https://npsnm.org/wildflowersnm/Silene_acaulis.html) [c] [Schneider, Geum](https://wildflowersearch.org/schneider/Geum%20rossii.html) [d] [Colorado Wild Buds](https://coloradowildbuds.com/geum-rossii.html) [e] [Wikipedia](https://en.wikipedia.org/wiki/Silene_acaulis) [f] [American Southwest, Silene](https://www.americansouthwest.net/plants/wildflowers/silene-acaulis.html) [g] [American Southwest, Geum](https://americansouthwest.net/plants/wildflowers/geum-rossii.html) [h] USFS RMRS-GTR-10, *Carex elynoides* sheet, seen only in search extracts [i] [Wildflower Center, Kobresia](https://www.wildflower.org/plants/result.php?id_plant=KOMY) [i2] [Wildflower Center, Silene](https://www.wildflower.org/plants/result.php?id_plant=siac) [j] [Go Botany](https://gobotany.nativeplanttrust.org/species/silene/acaulis/) [k] [CoNPS alpine turf](https://conps.org/project/alpine-turf/) [l] [SummitPost](https://summitpost.org/alpine-avens-acomastylis/52383) [m] [Niwot Ridge LTER](https://nwt.colorado.edu/field_trip/acoros.html) [n] [Taye 1995](https://archive.org/download/biostor-239222/biostor-239222.pdf)

The PLANTS codes are from memory, not checked.

## How much ground they cover

| Quantity | Value | Mark | Source |
|---|---|---|---|
| Plant cover, 18 upland sedge sites, Uinta Mountains, Utah, 3,512 to 3,768 m, quartzite | 20 to 99 % | M | [Briggs and MacMahon 1982](https://archive.org/download/biostor-238718/biostor-238718.pdf), table 1 |
| Mean of the ten sites whose scanned row adds up to 97 to 101 % (99, 66, 73, 20, 67, 61, 79, 63, 39, 99) | 67 % | D | same |
| Rock cover | 0 to 50 % | M | same |
| Standing crop | 37 to 206 g/m^2; avens and sedge 48, sedge, Kobresia and grass 83 | M | same (the last two from Lewis 1970 as quoted there) |
| Plant species in one site | 8 to 17 | M | same |
| Commonest community of that range | "Geum-sedge" | M | same |
| Cushion plants | windswept ridgecrests, thin soil, bedrock and frost rubble, with blackroot sedge and avens | M | Taye 1995 |
| Avens | the most common species of the mesic meadow on north and east slopes; deep soil, moderately long snow | M | Taye 1995 |
| Sedge and grass on warm south and west slopes | bare soil generally visible between the plants | M | Taye 1995 |
| Kobresia | where little snow gathers | M | Briggs 1982 (citing Bell and Bliss 1979) |
| Avens meadow, avens alone | 20 to 50 % | X | USGS vegetation classification, unit 684334 |
| Cushion plant community, all plants | 10 to 50 %, rest rock | X | same, unit 899280 |
| Campion cushions per m^2, share of petals over a cushion at peak | not found | | |
| Wasatch plots above treeline | not found | | |

## Colour (linear Rec.709)

No spectrum of these plants was found. **E** from the nearest rows of [measured-optics.md](../measured-optics.md):
sedge blade = cottongrass sedge 0.088 / 0.104 / 0.036; dead blades in the tuft = 0.195 / 0.155 / 0.112, as the grass layer draws them; a quarter of the blades dead (E) gives the living turf 0.115 / 0.117 / 0.055 (**D**). Autumn turf = golden dry grass, Colorado 0.221 / 0.159 / 0.081. Avens leaf 0.066 / 0.090 / 0.036, darker than fescue; autumn 0.120 / 0.038 / 0.026; withered 0.120 / 0.075 / 0.045. Campion leaf 0.085 / 0.118 / 0.042; petal 0.560 / 0.190 / 0.400; avens petal 0.700 / 0.500 / 0.015.

## The form (`alpine_cushion.rs`)

- `stand(position, rock, snow, plant cover, elevation)` picks fellfield, sedge turf or avens for a colony of about 3 m, from the scores the alpine field already holds. Integers only. Thresholds and colony size are **E**.
- `cushion` / `radius` / `height` / `flower`: one campion at most per 50 cm cell, 5 to 40 cm wide, lobed outline that keeps the area, dome 2.5 to 7.6 cm, flowers on a spiral 12 mm apart, 5 to 80 % of them open at peak (**E**).
- `rosettes`, `rosette`, `leaf`: avens as single shoots that make a mat. Mean leaf 15 cm at 3,000 m, 3.8 cm from 3,300 m up; the ends are measured ("below treeline", "tundra"), the straight line between them is **E**.
- `tuft`, `blade`: blackroot sedge, leaves 7 to 14 cm longest, one drawn blade for four real ones. Tuft base 2 to 3.6 cm and 230 tufts per m^2 are **E**, set so that the leaf area index (1.1) agrees with a standing crop near 110 g/m^2 at 10 mm^2/mg (specific leaf area **E**); measured crop 37 to 206.
- `avens_colour`, `turf_colour`, `campion_colour`, `bloom_pm`: the year by elevation. The months are measured, the days are **E**: at 3,300 m campion peaks 22 June to 15 July, avens 29 June to 25 July; avens is red from about 9 September to 19 September and turning from 16 August; turf is tan by 25 September.
- `far(stand, day, elevation)`: cover and mean colour with petals.

| Stand | cover, form | sources |
|---|---|---|
| Fellfield: 45 tufts, avens 12 %, campion 6 % | 0.30 | 10 to 50 % (X); Uinta plots 20 to 99 % |
| Sedge turf: 230 tufts, avens 10 %, campion 1 % | 0.59 | Uinta mean 67 % |
| Avens mat: 42 %, 60 tufts | 0.55 | avens alone 20 to 50 % (X) |

Tests: sizes over 4,000 to 20,000 addresses; same address, same plant; leaves, blades, cushions and petals painted on a millimetre grid agree with `far` in cover and colour within 3 %; season. The crowding factors (avens 0.87, sedge 0.36) were fitted to that painting, so the test guards near against far, not against nature.

## Wiring (for col-herbs, not wired)

1. **Grass, the largest gain.** `layers/grass/src/species.rs`: add the entry and the profile, and let `alpine_cover` (`lib.rs`) write the share into that profile's channel instead of `hi[0]` (index 4). There are five profiles today and the two RGBA weight maps have eight channels; check every place that counts five (`NUM_PROFILES`, the shader).

```rust
// one clump = nine tufts, blades twice as wide again, so that the count stays near today's (26 clumps per m^2)
Species { code: "CAEL3", name: "blackroot sedge", green: [0.088, 0.104, 0.036], green_t: 0.06, cured: [0.221, 0.159, 0.081], cured_share: -0.25, head: [0.12, 0.085, 0.045], leaf_m: 0.105, culm_m: 0.115, width_m: 0.004, base_r_m: 0.11, lean: [0.15, 0.80], droop: 0.3, crown_r_m: 0.14, leaves: 80, culms: 8, involute: true, head_type: 1 },
Profile { name: "alpine sedge turf", slots: [("CAEL3", 0.90), ("POSE", 0.10), ("POSE", 0.0), ("POSE", 0.0)], density: 26.0, ground: [0.115, 0.117, 0.055], fill: 0.45 },
```
   `ground` is the turf's own mean, because 26 clumps cannot close the sward. Cost and look: not tried.
2. **Season in `alpine.slang`.** Line `float3 leaf = lerp(dry, lush, lush)`: put `turf_colour(day, h)` and `avens_colour(day, h)` into the `AlpineFrame` as two float3 and use `leaf = lerp(turf, avens, smoothstep(0.55, 0.80, lush))`; multiply `bloom` by `bloom_pm / 1000`. In July this stays within about 13 % of today's mean; in September the wet hollows turn maroon and the dry turf tan.
3. **Flower colours in `alpine.slang`:** replace the orange red kind (0.50 / 0.09 / 0.03) by campion pink 0.560 / 0.190 / 0.400 on dry ground and make yellow the commonest kind. One flower is 12 to 20 mm wide, not a 31 mm cell.
4. **Cushion relief in `alpine.slang`:** drop the 1 m size (k = 0) on turf; keep 25 cm only on fellfield, at a fill of 0.10 to 0.15 in place of 1.0.
5. **Flowers layer:** new `Form::Cushion` (dome from `height`, flowers from `flower`) and `Form::Avens` (pinnate leaves, up to 13 pairs). The table holds 12 species at most and is full. Until there is room, set the `Alpine` habitat weight of AQCO, LUAR3 and PECY3 to 0 above 3,200 m: they stand 45 to 50 cm tall there.
