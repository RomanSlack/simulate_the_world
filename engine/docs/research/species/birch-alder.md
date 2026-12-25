# Water birch and thinleaf alder: the creek-edge thicket

*Betula occidentalis* Hook. (BEOC2) and *Alnus incana* ssp. *tenuifolia* (ALINT; USU still lists it as *A. tenuifolia*).
Form in code: `layers/trees-broadleaf/src/forms/birch_alder.rs`. Written 2026-12-25.

**measured** = the source gives it. **derived** = sum shown. **estimate** = judgement, mine unless a source is named.
FEIS, Flora of North America and the USGS vegetation pages refused our reader (403), so nothing here cites them.

## What the engine draws wrong today (biggest first)

1. **Birch is a small tree on 4 to 8 stems.** Real clumps have 12 to 25 stems fanned out of one base, about as wide as tall.
2. **Alder turns birch gold in autumn** (`aspen.slang` on `swarm/canyon`: `min(species - SP_ASPEN, 2)`). It goes from green to brown.
3. **No clump leans to the water**: yaw is random, every crown is centred on its foot.
4. **Birch bark is one colour.** Its pale horizontal lines are what people recognise it by.
5. **Birch climbs too high**: kept to 2,350 to 2,600 m; 74 of 77 Wasatch records are below 2,000 m.
6. **Alder stems are too dark**: 0.12 / 0.105 / 0.085, against pale grey in winter photos.
7. **Birch turns too early**: on aspen's day (25 September). Photos show it about 12 days later.

## Form

| quantity | water birch | thinleaf alder | status | source |
|---|---|---|---|---|
| height | averages under 20 ft (6.1 m); occasionally 30 to 40 ft | dense canopy 15 to 25 ft (4.6 to 7.6 m); 25 ft, may reach 40 ft | measured | [1] [2]; [5] [6] |
| height used | 3.0 to 8.5 m, mean 5.75 | 3.5 to 7.6 m, mean 5.55 | derived from the row above | |
| low bands | 1.5 to 2.5 m "narrow band of shrubs" in Colorado | | measured, not used: a different site type | [5] |
| crown width over height | 0.90 (0.6, 0.6, 1.1, 1.2 on four whole clumps) | 0.95; planted trees 15 to 25 ft high and as wide | birch: estimate by eye; alder: derived, a little under the arboretum's 1.0 | [P]; [4] |
| stems per clump | 12 to 25 at about 1 m height, on 5 clumps | 4 to 9 | birch: counted in photos; alder: estimate (canyon lane) | [P] |
| stem diameter | under 8 in (0.20 m) on average | not found | measured | [1] |
| dbh over height, all stems as one | 0.034 | 0.026 | derived: sqrt(4 x 9^2 + 13 x 3.5^2) = 22 cm at 6.5 m, stem sizes estimated; alder: canyon lane's estimate | |
| stem angle from vertical | leaders 5 to 30 degrees, outer stems 45 degrees and more | same form used | estimate from photos | [P] |
| lean to the water | crown centre 0.10 of the height toward the water | same | **estimate**: photos show clumps that hang over creeks, none allows a mean | [P] |
| twigs | slender, drooping | slender, orange lenticels | measured (words) | [1] [2]; [3] |
| spread | from the base | suckers, thicket-forming | measured (words) | [1]; [6] [7] |
| crown LAI | 2.8 | 3.2 | estimate (kept) | |

## Leaves, cones, bark

| quantity | water birch | thinleaf alder | status | source |
|---|---|---|---|---|
| blade length | 1 to 2 in, about 1.5; 40 to 50 mm (to 75) | 2 to 4 in (51 to 102 mm) | measured | [1] [2] [8]; [3] [6] |
| blade used | 42 mm, width 0.76 of length (3/4 to 1 1/2 in; 25 to 45 mm) | 75 mm, width 0.68 (estimate) | derived | |
| surface | shiny green | dull dark green above, paler below | measured (words) | [1]; [6] |
| reflectance R / G / B | 0.057 / 0.083 / 0.035 | 0.088 / 0.119 / 0.039 | measured, relatives: paper birch n 31, *A. incana* n 8, both Quebec | [9] |
| 10 to 90% of G | 0.073 to 0.092 | 0.102 to 0.127 | measured | [9] |
| transmittance | 0.063 / 0.087 / 0.002 | 0.083 / 0.105 / 0.004 | measured, same leaves | [9] |
| in the entry | reflectance less 0.02 gloss, as species.rs does | same | derived | |
| cones | hanging catkin 1 to 1 1/4 in, falls apart when ripe | woody, 1/3 to 1/2 in, persistent | measured | [1] [2]; [3] [6] |
| bark | thin, shiny, copper to dark red-brown or purple, long horizontal lenticels | thin, smooth, grey-green to red-brown, pale lenticels | measured (words) | [1] [2]; [6] [7] |
| bark albedo | 0.115 / 0.058 / 0.040 (kept). Thin stems 0.097 / 0.053 / 0.033 | 0.20 / 0.185 / 0.16. Photo: 0.25 / 0.25 / 0.25 | estimate; the photo values are stem over snow, below | [P] |
| lenticels | 10 to 22 mm long, 2.4 mm high, 9 mm apart up the stem, 13% of the bark, 0.30 / 0.26 / 0.20 | | estimate from 3 close-ups, scaled by a trunk of 10 to 15 cm | [P] |

Why paper birch: *B. occidentalis* was long treated as a subspecies of it ([1] lists the synonym). All 159 birch leaves in the set: 0.071 / 0.097 / 0.047.
**A conflict to look at:** the measured alder leaf is brighter than the birch leaf, while field guides call alder dull and dark. Eight leaves from three sites do not settle it.

Bark against snow. Birch, overcast: stem 0.072 / 0.041 / 0.025 over snow 0.687 / 0.738 / 0.800, times 0.85 (snow) / 0.93 (light on an upright stem).
Alder, low sun: stem over sunlit snow, times 0.8 (snow) times 0.57 (sine over cosine of a 30 degree sun). A phone's tone curve is in both, so read them as within a factor of about 1.5.

## Season

Autumn records with photos ([P], elevation from the National Elevation Dataset):

| date | place | birch |
|---|---|---|
| 25 Sep 2026 | 1,773 m | green, first yellow leaves |
| 6 Oct 2025 | 1,755 m | about half |
| 11 Oct 2025 | 1,915 m | yellow with green |
| 13 Oct 2024 | 1,574, 1,963 and 1,975 m | yellow to gold |
| 26 and 27 Oct 2024 | 1,903 and 1,657 m | yellow, part of the leaves down |
| 22 Nov 2025 | 1,625 m | on the ground, orange-brown |

Birch: middle of the turn about day 281, engine 268.5 (**derived**, few plants). USU calls the colour "dull yellow" [2].
Alder: green on 3 October (1,572 m), light green on 10 October (2,662 m), green with dry brown leaves on 17 October. USU: "Fall Color: No" [3].
Colour for the turned leaf: 0.15 / 0.13 / 0.055, **estimate** between its green and `litter_broadleaf` (0.227 / 0.157 / 0.096).

## Where they grow

| quantity | value | status | source |
|---|---|---|---|
| Red Butte Canyon, 1,530 to 2,510 m | streamside plants are "chiefly" water birch and mountain alder, with dense stands of red-osier dogwood and willow at intervals | measured, Wasatch | [10] |
| next strip outward | Gambel oak, box elder, bigtooth maple, many 9 to 18 m tall; cottonwoods widely scattered | measured, Wasatch | [10] |
| birch elevation, Utah | 4,000 to 8,800 ft (1,220 to 2,680 m) | measured | [1] |
| birch, Wasatch records | n 77: 10 / 50 / 90 / 95% at 1,321 / 1,619 / 1,915 / 1,981 m, highest 2,462 m | measured, where people walk | [P] |
| alder, Wasatch records | n 28, 1,288 to 2,675 m; half of them between 2,640 and 2,680 m, in only six 300 m squares | measured, clustered | [P] |
| alder, Colorado | 2,000 to 2,900 m | measured | [5] |
| birch against alder | birch "at slightly lower elevations and on lower-gradient stream reaches" | measured | [5] |
| split, one record per 300 m square | 1,400 to 2,000 m: 50 birch, 7 alder. Above 2,200 m: 1 birch, 9 alder | measured | [P] |
| split used | 850 of 1,000 birch to 1,950 m, falling to 100 at 2,350 m | derived | |
| cover where birch leads | 15 to 90%; Gunnison basin 40 to 90%, alder up to 40% beside it | measured | [5] [11] |
| cover where alder leads | 20 to 95% | measured | [5] |
| band width | up to 30 m on wide floodplains; in steep narrow reaches squeezed between boulders at the water | measured | [11] [5] |
| spacing along one bank | about 8.6 m between birch clumps | derived: width 0.9 x 5.75 = 5.2 m over a cover of 0.6, one row | |

## Wiring

For `col-trees`. Base: `swarm/canyon`, which has alder as species 11 and the bank belt.

1. `species.rs`: copy the numbers of `WATER_BIRCH` into entry 8 and `THINLEAF_ALDER` into entry 11.
2. `crown.rs`, `grow_crown`, for "BEOC2" and "ALINT": take the stems from `clump(sp, seed)` with `seed` from the archetype's `rng.u32()`:
   `stems = c.len()`, `side = (cos, sin)(azimuth)`, `lean = lean.tan()`, `rs = |foot| * h`, stem top `fork * top`. Add `OVERHANG * h` to the envelope's `c.x`.
   Radii come from the pipe model; `Stem::dbh` is there if you want leaders thicker than the rest.
3. `pass.rs`, `to_placed`: for these two, `a = yaw(t.look[2], to_water)`, `to_water` in the same east-north frame. `Streamside` knows the channel; without a creek keep the random yaw.
4. `streamside.rs`: multiply the birch density by `birch_per_mille(h) / 1000` and the alder density by the rest, and raise both covers to 0.70. `h` there is ellipsoidal: add 16 m. Birch `top` then is not needed.
   Red-osier dogwood at 0.55 leads the bank today; Red Butte has it "at intervals": 0.30 is my estimate.
5. `season.slang`: a kind 3 for alder: no gold, `refl` 0.15 / 0.13 / 0.055, `trans` 0.10 / 0.08 / 0.01 (estimate). Birch: `turn` 12.5 days later.
6. Bark shader, species 8: `lerp(bark, LENTICEL_RGB, lenticel)` with `uv.x * arc` and `uv.y` in mm, faded to `BIRCH_BARK_FAR` once a pixel covers more than about 5 mm. Alder cones and birch catkins are not modelled.

Cost to watch: three times the birch stems in the wood mesh. Crown area per clump grows 1.7 times (0.90 against 0.62 wide, a little lower), so the placement must keep dividing by `mean_crown_area` (streamside does).

## Sources

All opened 2026-12-24 or 25.

- [1] [USU Range Plants, Water Birch](https://extension.usu.edu/rangeplants/shrubs-and-trees/birch-water)
- [2] [USU Tree Browser, Birch, Water or River](https://extension.usu.edu/treebrowser/catalog/birch-water-river.php)
- [3] [USU Tree Browser, Alder, Thinleaf or Mountain](https://extension.usu.edu/treebrowser/catalog/alder-thinleaf-mountain)
- [4] [USU Varga Arboretum, Thinleaf Alder](https://extension.usu.edu/botanicalcenter/trees-of-varga-arboretum/thinleaf-alder.php)
- [5] [Colorado Natural Heritage Program, Riparian Plant Associations of the Rio Grande and Closed Basin Watersheds](https://mountainscholar.org/bitstreams/045865c8-f4b9-47e8-8e5b-f3f0d5f20c29/download)
- [6] [Virginia Tech Dendrology, thinleaf alder](https://dendro.cnre.vt.edu/dendrology/carddetail.cfm?ID=824)
- [7] [USDA PLANTS guide, thinleaf alder](https://plants.usda.gov/DocumentLibrary/plantguide/pdf/cs_alin2.pdf)
- [8] [Trees and Shrubs Online, *Betula occidentalis*](https://www.treesandshrubsonline.org/articles/betula/betula-occidentalis/)
- [9] [CABO 2018-2019 leaf spectra, EcoSIS](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2), converted with `layers/materials/tools/spectra_to_rgb.py`
- [10] [Ehleringer et al. 1992, Red Butte Canyon Research Natural Area, Great Basin Naturalist 52(2)](https://collections.lib.utah.edu/dl_files/da/90/da90038219f2d970c10d083a94483a8f55a1225c.pdf)
- [11] [Riparian Vegetation of the Gunnison River Basin, Colorado, 1995](https://mountainscholar.org/bitstreams/e0702ada-be7b-41e8-8f4c-69504b0f90ab/download)
- [P] iNaturalist research-grade records, 39.9 to 41.35 N, 112.1 to 111.3 W, position within 100 m, elevations from [Open Topo Data NED10](https://www.opentopodata.org/). Photos looked at, not kept in the repo:
  birch [257614316](https://www.inaturalist.org/observations/257614316), [5836305](https://www.inaturalist.org/observations/5836305), [403687542](https://www.inaturalist.org/observations/403687542), [247312608](https://www.inaturalist.org/observations/247312608), [353237323](https://www.inaturalist.org/observations/353237323), [249498025](https://www.inaturalist.org/observations/249498025), [311229146](https://www.inaturalist.org/observations/311229146), [244981386](https://www.inaturalist.org/observations/244981386); alder [105835958](https://www.inaturalist.org/observations/105835958), [103787255](https://www.inaturalist.org/observations/103787255), [187941598](https://www.inaturalist.org/observations/187941598), [407341467](https://www.inaturalist.org/observations/407341467).
