# Red pickleweed, iodinebush and inland saltgrass on the shore of Great Salt Lake

Subjects: red pickleweed or red swampfire (*Salicornia rubra*, SARU, annual), iodinebush (*Allenrolfea occidentalis*, ALOC2, shrub), inland saltgrass (*Distichlis spicata*, DISP). All three are native in Salt Lake County (iNaturalist marks them native there, 17, 12 and 13 research grade records; `layers/ecology/data/species.csv`: PLANTS and WCVP native), so they belong in the Natural Present (ADR 0004). Form in code: `layers/wetland/src/forms/pickleweed_saltgrass.rs`. Shore distances and lake level: `lakeshore.md` on `swarm/scout-lakeshore`.

**M** measured (the source gives it), **D** derived (sum shown), **E** estimate (judgement, no source). "Extract": only a search engine's extract of the page was read, not the page. Flora of North America, SEINet, USGS NVCS, PubMed Central and the USDA ecological site pages refused or did not answer; the *Salicornia* pigment study was read through Europe PMC.

## Who grows where

| Quantity | Value | Basis |
|---|---|---|
| Order from the lake up, Goshen playa, Utah | pickleweed lowest, Utah swampfire (*Sarcocornia utahensis*) in the middle, iodinebush highest; each in stands of its own | M [a] |
| Total soluble salts of the soil, Goshen, third week of August | pickleweed stands 22,819 to 26,909 ppm; iodinebush 26,401 to 27,037 ppm, one stand 13,095; saltgrass over nearly the whole range | M [b] |
| Soil moisture in the same week | iodinebush and saltgrass both on 3 to 32 %; iodinebush best on the moister soils | M [b] |
| Commonest species of the Goshen study | pickleweed (constancy times frequency 2278) | M [b] |
| Water edge to first green patch at the engine's level (1,282.3 m) | Farmington Bay 60 m, south shore 1.7 km (medians) | M, scout-lakeshore |
| The same as height above the lake | 0.02 m and 1.4 m | D: 60 m x 0.039 %, 1,700 m x 0.080 % |
| Heights in code | pickleweed 0.10 to 0.90 m, iodinebush from 0.60 to 2.20 m, saltgrass from 0.90 m; borders shift by up to 0.15 m per patch | E, between the two shores |
| Share of its belt that a plant holds | pickleweed 45 %, saltgrass 60 %, bare mud between | E |

## Pickleweed

| Quantity | Value | Basis |
|---|---|---|
| Height | 1 to 8 inches = 2.5 to 20 cm (M [c]); up to 10 inches (M [d]); 5 to 25 cm (flora, extract); "ankle-high" in Utah (M [e]) | code 4 to 24 cm |
| Density | not found for this species. *S. ramosissima*, an inland relative in Europe, up to 51,558 per m^2 (extract) | code 60 to 400 per m^2 (E) |
| Density against height | denser and shorter where saltier | M, words only [d]; code: 60 per m^2 at 8 to 24 cm, 400 per m^2 at 4 to 12 cm (E) |
| Shape | one upright jointed stem, opposite branches spreading or rising, shorter toward the top; some without branches | M [c] |
| Joints of the spike | about 2 (to 2.5) mm long and as thick | M [f] |
| Spikes | 0.375 to 2 inches = 1 to 5 cm (M [c]); 0.5 to 3 (5) cm (flora, extract) | code 1 to 3 cm |
| Stem and branch thickness | 2 to 3 mm (E, from the joints) | |
| Branch pairs, angle from the stem | 2 to 6, 30 to 50 degrees | E |
| Flowers | July to August | M [c] |

### Colour by date (the point of this plant)

- **It is not an autumn colour only.** At Goshen "bright red" plants stood in full sun in **May 2020**, and on **25 June** red and green plants were cut side by side in full sun. Shaded red plants turned bright green within weeks. (M [g])
- Share of red among the red and green pixels in research grade photos from Utah, iNaturalist, one per observation, my own count (M, small samples, photographers prefer red plants):

| Month | May | June | July | August | September | October | November |
|---|---|---|---|---|---|---|---|
| Photos counted | 3 | 5 | 5 | 7 | 14 | 12 | 6 |
| Red share | 0.18 | 0.07 | 0.33 | 0.68 | 0.79 | 0.80 | 0.75, drying |

- Seed protocol for the species: light green in summer, "dark, ruby red" in fall (M [d]). A photographer's note from Cache Valley, 21 October 2010: "deep, dusty rose" (M [e]).
- Code: each patch of about 3 m has its own turning day: 20 % start to turn between 30 April and 14 June (dry, open flats), 62 % between 4 July and 23 August, 18 % stay green until they dry. Turning takes 21 days. (D for the shares, fitted to the row above and to [g]; E for patch size.) So on 25 June about one patch in five is red.
- Dry: the plants die from mid October and stand as pale brown skeletons until spring (E). Seedlings mid April (E).

Reflectance, linear Rec.709. No spectrum found; ratios come from the photos (uncalibrated, and the pixel rule R > 1.9 G or G > 1.08 R favours clear colours), brightness from measured leaves:

| Part | Value | Basis |
|---|---|---|
| Green | 0.104 / 0.120 / 0.041 | D: photo median April to July 0.136 / 0.156 / 0.053, scaled to G 0.12 (willow leaf 0.118 in `measured-optics.md`) |
| Red | 0.165 / 0.054 / 0.026 | D: photo median September and October 0.216 / 0.070 / 0.034, times the same 0.77 |
| Dry | 0.221 / 0.159 / 0.081 | E: weathered dry grass, one sample in `measured-optics.md` |

## Iodinebush

| Quantity | Value | Basis |
|---|---|---|
| Height | 3 to 15 dm (flora, extract); up to 1.8 m (M [h]) | code 0.4 to 1.2 m |
| Crown width | 1.0 to 1.8 times the height | E |
| Joints | (2) 3 to 5 (10) mm long, 1 to 4.5 mm thick | flora, extract |
| Cover | under 1 % to 20 % (USGS vegetation classification, extract) | code about 10 %: one bush per 3 m cell |
| Stand | on raised sandy hummocks (flora, extract) | code hummock 0.10 to 0.35 m (E) |
| Colour | green, somewhat glaucous (extract); Utah photos green May to September, 3 of 4 more red than green in November (M, tiny sample) | |
| Reflectance, green | 0.094 / 0.115 / 0.042 | D: photo median April to July 0.109 / 0.149 / 0.055 and August to October, ratio 0.82 / 1 / 0.36; brightness as above |
| Reflectance, wood and late shoots | 0.150 / 0.105 / 0.070 | E |

## Inland saltgrass

| Quantity | Value | Basis |
|---|---|---|
| Height | 15 to 45 cm, generally not over 30, dwarfed on very salty ground | M [i]; code 10 to 30 cm |
| Shoots in a pure stand | 2,000 to 3,000 per m^2; **Ogden Bay, Utah: over 2,000** | M [i] |
| Shoots at Fish Springs, Utah | 48 to 634 per m^2 (4.5 to 58.9 per ft^2) | D from M [i]; code thins to this at patch edges |
| Leaves | 2 to 12 cm long, 1 to 3.5 mm wide, stiff, spreading, crowded, in two rows | M [i]; two rows E |
| Green leaves per shoot | June 1.5 to 2.0, July 4.0 to 5.0, August 4.1 to 4.7, September 3.8, October 0 to 1.5 | M, Saskatchewan [i] |
| Cover | 18 to 99 % in five zones at Utah Lake | M [i] |
| Growth | rhizomes to 1.8 m long at Goshen, 10 to 30 cm deep: a sod, never bunches | M [i] |
| First growth, flowers, western Utah | 2 to 14 April; 30 May to 10 June | M [i] |
| Brown | Utah photos: mostly green in August, 10 of 13 brown in November (M, small sample); code 1 September to 5 November (E) | |
| Heads | 1 to 7 cm, 2 to 20 spikelets | M [i] |
| Colour | `GREEN` and `STRAW` of `layers/grass` stay | no spectrum found |

## The engine today (read at 6d5471657, not rendered)

| What | Drawn | Sources | |
|---|---|---|---|
| Pickleweed (`wetland.slang`, `shore`) | one olive, 0.150 / 0.135 / 0.068, mixed with saltgrass, from 1.0 m above the lake, same all year | own belt below the saltgrass, green to red by date | **missing, most visible** |
| Iodinebush | nowhere | the shrub of the upper flat, about 10 % cover | missing |
| Saltgrass stand (`grass`, profile 2) | 8 x 0.50 = 4 bunches per m^2 of 70 leaves = 280 leaves per m^2 | 2,000 to 3,000 shoots x 4 to 5 leaves = 8,000 to 15,000 | 30 to 50 times too few leaves, a twentieth of the leaf area (0.065 against 1.3, D), and bunches in place of a sod |
| Saltgrass leaf length | 14 cm | 2 to 12 cm | too long |
| Saltgrass culm, leaf width | 20 cm, 2.5 mm | inside | keep |
| Cured share on 25 June | 0.15 | green, before its peak | keep |
| Basin wildrye on profile 2, down to the water | 10 %, 1.6 m culms | not a plant of the salt flat's edge | place-saltlake reported it |

## Far form

`pickleweed_cover()` 0.52 inside a patch, so 0.23 over the belt (D: x 0.45); `iodinebush_cover()` 0.12; saltgrass leaf area 1.3 per ground area, which hides about half the ground from above (D: 1 - exp(-0.5 x 1.3) = 0.48, the 0.5 is E). Colours by day, printed by the test:

| Day | Red share | Pickleweed belt | Saltgrass sod |
|---|---|---|---|
| 15 Jan | dry | 0.221 / 0.159 / 0.081 | 0.330 / 0.235 / 0.112 |
| 16 May | 0.03 | 0.106 / 0.118 / 0.041 | 0.195 / 0.174 / 0.076 |
| 25 Jun | 0.19 | 0.116 / 0.108 / 0.038 | 0.121 / 0.141 / 0.056 |
| 20 Jul | 0.28 | 0.121 / 0.102 / 0.037 | 0.093 / 0.128 / 0.049 |
| 16 Aug | 0.60 | 0.141 / 0.080 / 0.032 | 0.093 / 0.128 / 0.049 |
| 22 Sep | 0.82 | 0.154 / 0.066 / 0.029 | 0.170 / 0.163 / 0.069 |
| 27 Oct | 0.82, drying | 0.174 / 0.093 / 0.044 | 0.297 / 0.220 / 0.103 |

Reflectances of the parts, without the shade between them. Far tint: `lerp(mud, colour, cover)`.

## Wiring (nothing here is built or rendered)

`layers/wetland/src/lib.rs`: `pub mod forms { pub mod pickleweed_saltgrass; }` (together with `cattail_bulrush`).

A. Shore colour, `wetland.slang`, `shore()`: a pickleweed belt under the saltgrass. Put this before `// Pickleweed and saltgrass come in above the salt.`; `x`, `c`, `e`, `f` exist there. Colours are those of 25 June, the season the layer draws; the layer has no date input yet.

```
// Red pickleweed: patches between the wet mud and the saltgrass, one in five red on 25 June.
float belt = smoothstep(0.10, 0.25, x) * (1.0 - smoothstep(0.75, 1.05, x));
float held = smoothstep(-0.05, 0.15, c.x + 0.6 * e.x);
float3 saru = lerp(float3(0.104, 0.120, 0.041), float3(0.165, 0.054, 0.026), smoothstep(0.35, 0.50, e.x - 0.5 * c.x));
alb = lerp(alb, saru * (1.0 + 0.3 * f.x), 0.52 * belt * held);
```

The thresholds of `held` (goal 0.45 of the belt) and of the red patches (goal 0.19) are guesses about the spread of `wave_f`: measure both shares once and shift them. The same line's saltgrass colour, 0.150 / 0.135 / 0.068, is redder than green sod over mud in June; with this table: `lerp(alb, float3(0.121, 0.141, 0.056) * (1.0 + 0.4 * f.x), 0.48 * grass)`.

B. Date, once the layer gets one: `pickleweed_mean(day)`, `mean_red(day)` and `saltgrass_day(day)` on the CPU, two colours and one share into the frame constants.

C. Near plants: for each 1 m cell `pickleweeds(cell, salt(patch), seed)`, kept where `ground(patch(x, y), height)` is `Pickleweed`; `stems()` gives 5 to 13 jointed cylinders each. `iodinebush(cell, height, seed)` gives one bush per 3 m cell; it needs a crown from the shrub layer. The wetland mesh pass places plants only inside its marsh field, so the shore needs its own cell loop: a task, not a line.

D. Saltgrass in `layers/grass/src/species.rs`, entry DISP: `leaf_m: 0.07` (now 0.14), `width_m` and `culm_m` stay. Alone this makes the sod still thinner, so take it only with more leaves or with the sod in the ground colour: profile 2 `ground` (0.25, 0.22, 0.15) mixed 0.29 toward the June sod gives **0.213 / 0.197 / 0.123** (D: 0.60 patches x 0.48 cover). `fill` has to be fitted again afterwards. The better form is a sod tile, not a bunch.

## Missing

Pickleweed density in Utah, any reflectance spectrum of the three, heights of the belts above the lake (surveyed), Utah swampfire (the middle belt at Goshen, not in the form), the cover tables of the USDA sites R028AY132UT and R028AY024UT (server down).

## Sources

- [a] Koide et al. 2022, Western North American Naturalist 82(2), abstract: https://scholarsarchive.byu.edu/wnan/vol82/iss2/11/
- [b] Skougard and Brotherson 1979, Great Basin Naturalist 39(1): https://archive.org/download/biostor-126342/biostor-126342.pdf
- [c] Minnesota Wildflowers: https://www.minnesotawildflowers.info/flower/red-saltwort
- [d] Species protocol SARU, University of Washington: https://courses.washington.edu/esrm412/protocols/2026/SARU.pdf
- [e] Wild About Utah: https://wildaboututah.org/?p=1532
- [f] Flora of the Pacific Northwest, revised key: https://www.pnwherbaria.org/florapnw/treatmentpdfs/Salicornia_FloraPNW_Revised.pdf
- [g] Jensen and Koide 2021, Plant-Environment Interactions, doi:10.1002/pei3.10061 (text through Europe PMC, PMC10168037)
- [h] https://en.wikipedia.org/wiki/Allenrolfea_occidentalis
- [i] FEIS, *Distichlis spicata* (first half of the page read): https://research.fs.usda.gov/feis/species-reviews/disspi
- Photos: iNaturalist API, place Utah (52), research grade, first photo of up to 14 observations per month, read 2026-12-25. No photo is stored or used by the engine.
