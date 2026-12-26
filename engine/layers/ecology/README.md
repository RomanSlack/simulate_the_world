# Layer: Ecology (`ecology`)

**Maturity:** M1 (Specced). Crate `stw-ecology` holds the community field (`ecology-0005`: CPU reader, GPU layout, Slang twin); not yet run by the engine. Data tables from `ecology-0003` (`data/`, built by `tools/`).
**Bands:** B0-B4. B0 to B1 as a land-surface material; B2 to B4 as individual plants handed to the plant layers. Nothing of its own in B5 and B6.
**Depends on:** `data-pipeline` (BpS, SSURGO/ecosite, climate, un-humaned terrain derivatives, human-footprint mask), `terrain` (height, slope, aspect at any level), `procgen-core` (keys, `seed4`, placement `candidates`/`survives`, `placement_version`), `core-coords` (`SimTime` for day of year), `world-state` (`EventView`: removed, spawned and grown plants; `Summary` of grown objects). Reads, when they exist: `soil` (surface reflectance, moisture), `geology` (rock exposure and reflectance), `snow-ice` (snow fraction and reflectance), `water-lakes` / `water-rivers` / `ocean` (water masks). Until then it uses its own placeholder tables, listed below.
**Depended on by:** `trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers`, `ground-litter`, `moss-lichen` (what grows where, how many, which species, how old, how big), `materials` and `render-core` material resolve (far-field land-surface material, B0 to B2), `snow-ice` (canopy gap fraction, which hides snow under forest), `fauna-*` and `behavior` (habitat), `sound-wind` (vegetation type), `bench` (reflectance, cover, composition and consistency tests).

## Purpose

`ecology` decides **what grows where**: for every point on land, which natural plant community is there, in which successional state, with which cover by layer (trees, shrubs, herbs, litter, crust, bare ground), which species in what proportions, at what density, and of what age and size. It turns those statistics into **individual plants** with stable `ObjectKey`s (position, species, age, target height and crown size) that the plant layers turn into geometry. It also owns the **far-field land surface**: the aggregated appearance of vegetation, litter, soil and rock (plus snow composited on top) seen from orbit to about 1 km, and it guarantees that this aggregate equals what the individual plants add up to when the camera arrives.

It is **not** responsible for: the shape, geometry, motion and shading of any plant (`trees-conifer`, `trees-broadleaf`, `shrubs`, `grass`, `flowers`); growth simulations of promoted trees (`trees-conifer` through `world-state`); soil colour and grains (`soil`); rock colour (`geology`); snow (`snow-ice`); water (`water-*`, `ocean`); removing human landforms from the terrain and hydrology (`data-pipeline`); BRDF models in general (`materials`; ecology owns only the far-field vegetation-mixture parameters).

## What reality looks like

### The Dive's plant communities

Elevation zones and communities are in [research 03 section 2](../../docs/research/03-earth-data-salt-lake-valley.md); summarised with what matters for this layer:

| Zone (approx. elevation) | Natural community (pre-settlement) | Likely LANDFIRE BpS (to confirm, `ecology-0003`) | Structure that dominates the view |
|---|---|---|---|
| Lake margin, playa, marsh (4,190 to 4,215 ft) | Pickleweed, iodinebush, inland saltgrass; hardstem and alkali bulrush, cattail at the deltas | Inter-Mountain Basins Playa; Arid West Emergent Marsh; Greasewood Flat | Mostly bare salt crust and mud from orbit; bulrush up to 15 ft (pioneer accounts) at the deltas |
| Valley floor (4,215 to 4,500 ft) | Greasewood, shadscale, saltgrass meadows west of the Jordan; tall basin wildrye meadows (1847: grass 4 to 6 ft) on moist bottoms; bunchgrass with basin big sagebrush on drained flats | Big Sagebrush Steppe/Shrubland; Greasewood Flat; riparian | Grass dominated over sagebrush at settlement (research 03); summer-cured grass |
| Jordan and canyon riparian | Fremont and narrowleaf cottonwood, box elder, willows over 20 ft (Clayton 1847), water birch, alder | Rocky Mountain Lower Montane-Foothill Riparian | Linear green corridors 50 to 500 m wide (estimate) |
| Benches (4,500 to 5,300 ft) | Bluebunch wheatgrass, Indian ricegrass, needle-and-thread, Sandberg bluegrass with Wyoming and basin big sagebrush; arrowleaf balsamroot; biological soil crust between bunches; **no cheatgrass** | Big Sagebrush Steppe | Grey-green shrubs 0.5 to 1.5 m on a tan matrix |
| Foothills (5,000 to 8,000 ft) | Gambel oak and bigtooth maple thickets, chokecherry, serviceberry, curl-leaf mountain mahogany, mountain big sagebrush openings, junipers | Gambel Oak-Mixed Montane Shrubland; Montane Sagebrush Steppe | Dense shrub thickets 2 to 6 m (estimate); maple red in autumn |
| Montane (7,000 to 10,000 ft) | Douglas fir and white fir on north slopes, aspen (seral and clonal), limber pine on ridges | Aspen Forest and Woodland; Dry-Mesic Montane Mixed Conifer | Strong aspect contrast: forest on north faces, shrub or grass on south faces |
| Subalpine (9,000 to 10,500 ft) | Engelmann spruce, subalpine fir, krummholz near treeline, tall-forb meadows, avalanche paths of aspen and willow | Subalpine Dry-Mesic and Mesic-Wet Spruce-Fir | Spire crowns; S5's 80-year fir is 14.2 m, crown radius 3.3 m |
| Alpine (above about 10,500 ft, Twin Peaks) | Sedge and grass turf (candidate genera Carex, Poa, Festuca, Trisetum, UNVERIFIED), cushion plants, fellfield, talus | Rocky Mountain Alpine Turf; Alpine Fell-Field | Continuous low turf in patches between rock; the Dive's landing blade comes from here |

**Measured over the Dive AOI (`ecology-0003`, LANDFIRE LF2016 Remap BpS at 30 m, -112.25 to -111.55 E, 40.42 to 40.85 N, 2,709 km^2 land):** 57 BpS models. Largest: Inter-Mountain Basins Montane Sagebrush Steppe 692 km^2 (elevation p5/p50/p95 1,311/1,431/1,784 m), Greasewood Flat 272 km^2 (1,284/1,289/1,348 m), Bigtooth Maple Ravine Woodland 262 km^2, Gambel Oak-Mixed Montane Shrubland 233 km^2 (+103 patchy, +39 continuous), Aspen Forest and Woodland 187 km^2 (p50 2,508 m), Aspen-Mixed Conifer High Elevation 138 km^2, Mesic Montane Mixed Conifer 136 km^2, Barren-Rock/Sand/Clay 88 km^2 (bimodal: salt flats at 1,280 to 1,320 m and summit rock), Subalpine Dry-Mesic Spruce-Fir 84 km^2 (p50 2,900 m; 37.6 km^2 on north aspects vs 3.7 km^2 on south). Corrections to the table above: there is **no Playa and no Emergent Marsh BpS** in the AOI (the lake margin is Greasewood Flat, Inter-Mountain Basins Montane Riparian and barren); there is **no Alpine Turf or Fell-Field BpS**: above 3,000 m LANDFIRE maps spruce-fir, barren rock, Alpine Dwarf-Shrubland (1.6 km^2) and Alpine/Montane Sparsely Vegetated (2.5 km^2). A 600 m disc around the Twin Peaks summit (40.5958 N, 111.7311 W) is 49% Subalpine Dry-Mesic Spruce-Fir, 28% barren, 13% Aspen-Mixed Conifer, 1.7% Alpine Dwarf-Shrubland. Per-aspect elevation percentiles, succession classes and composition are in `data/` (see Log 2026-12-11).

Zones shift several hundred feet lower on north aspects (research 03). The single best correlates of vegetation distribution across scales are climatic water balance terms, actual evapotranspiration and deficit (Stephenson 1998, *J. Biogeography* 25: 855-870), which depend on temperature, precipitation, aspect-driven insolation and soil water capacity. That is why the downscaling below uses lidar-derived insolation and wetness, not elevation alone.

### Cover, density, size (numbers to chase; most to be replaced by measured ESD, BpS and plot values in `ecology-0003`)

- **Big sagebrush canopy cover:** Wyoming big sagebrush commonly 5 to 25%, mountain big sagebrush 15 to 40% (FEIS species reviews of *Artemisia tridentata*; UNVERIFIED exact ranges). Plants 0.5 to 1.5 m tall.
- **Bare ground and crust:** in intact Great Basin shrub-steppe the interspaces between shrubs and bunchgrasses are bare soil or biological soil crust, which is dark and lowers surface albedo (Belnap et al. 2001, *Biological Soil Crusts: Ecology and Management*, BLM Technical Reference 1730-2; cover fractions UNVERIFIED). From orbit the bench and valley colour is therefore mostly soil, crust, litter and cured grass, not green leaves.
- **Trees:** subalpine stands about 500 to 2,000 stems per ha (UNVERIFIED order of magnitude, from the world-state spec). Earth holds about 3.04 x 10^12 trees (Crowther et al. 2015, *Nature* 525: 201-205).
- **Pre-settlement structure is a mosaic, not a single state.** Each LANDFIRE BpS model describes succession classes (early, mid open, mid closed, late open, late closed, labelled A to E) with cover and height ranges and the **reference percentage of the landscape in each class** under the natural fire regime (LANDFIRE BpS models, [landfire.gov/bps-models.php](https://landfire.gov/bps-models.php)). Those percentages are this layer's primary pre-settlement structure target. LANDFIRE's fire regimes include Indigenous burning, which ADR 0004 accepts.
- **Map accuracy caps expectations:** LANDFIRE vegetation map agreement is 51 to 83% by region ([research 04](../../docs/research/04-hill-climbing-and-evaluation.md), LANDFIRE PQCA plan).

### Colour and reflectance

- **Leaves:** a green leaf reflects about 0.04 to 0.08 in blue and red (chlorophyll absorption), about 0.10 to 0.15 at the 550 nm green peak, and 0.40 to 0.50 in the near infrared (PROSPECT leaf model, Jacquemoud and Baret 1990, *Remote Sens. Environ.* 34: 75-91; typical values, species tables in `materials`). Cured grass and sagebrush (silvery hairs) are much brighter in red; UNVERIFIED values to be measured from spectral libraries (USGS splib07).
- **Surface albedo (shortwave):** grass 0.16 to 0.26, coniferous forest 0.05 to 0.15, deciduous forest 0.15 to 0.20, desert 0.20 to 0.45, fresh snow 0.75 to 0.95 (Oke 1987, *Boundary Layer Climates*, 2nd ed., table 1.1). The valley (steppe, playa) is two to five times as bright as the forested Wasatch; the forest line on north faces is the main contrast feature from B1.
- **Angular effects:** vegetated surfaces are anisotropic: bright hotspot when the sun is behind the viewer, shadow-dominated forward scatter. MODIS models this with the linear RossThick-LiSparseReciprocal kernels (Lucht, Schaaf and Strahler 2000, *IEEE TGRS* 38: 977-998; Schaaf et al. 2002, *Remote Sens. Environ.* 83: 135-148).
- **Season:** the steppe greens in April to June and is cured (tan) by July; aspen and maple turn in late September (UNVERIFIED timing for the Wasatch; MODIS time series in `ecology-0004`). The Dive's date is not fixed yet (Open questions), and it changes the orbital colour of the whole valley.

### What the camera can resolve (1920x1080, 60 degree vertical field of view, 935 px per radian)

| Thing | Size | 1 px at camera distance |
|---|---|---|
| BpS / Landsat pixel | 30 m | 28 km |
| MODIS NBAR pixel | 500 m | 468 km |
| Tree crown (stand-grown subalpine fir; Bechtold 2004 crown width at DBH 30 cm is 3.5 m, CV 26%, rounded as in `trees-conifer`) | 4 m | 3.7 km |
| Sagebrush | about 1 m | 935 m |
| Bunchgrass tussock | about 0.3 m | 280 m |
| Forb | about 5 cm | 47 m |
| Grass blade width | about 3 mm | 2.8 m |

So the 30 m data is sub-pixel above 28 km (B1), individual trees become pixel-sized inside B2, shrubs inside B3, bunchgrasses at the B3/B4 boundary. Each placement class below starts existing where its plants approach a pixel.

### Realization noise (computed)

A cell holding N plants has a cover that deviates from its expected value by a relative standard deviation of about sqrt((1 + cv^2) / N) for Poisson placement (cv = coefficient of variation of crown area). For cv = 0.5, a 2 sigma error under 1 percentage point at 30% cover needs N >= 4,500. At 1,000 trees per ha that is a cell of about 200 m (cell level about 15 to 16); at 1 sagebrush per m^2 about 67 m (level 17). Finer than that, the actual plants in a cell, not the field's expectation, must drive the far-field appearance, or the surface will visibly brighten or darken when individuals appear (statistics flow, rule 4).

## Representation per scale band

Cell levels are `CellKey` levels (`procgen-core`); mean edge 9,220 km / 2^L (level 18 = 35 m, 21 = 4.4 m, 22 = 2.2 m, 24 = 0.55 m, 26 = 0.14 m).

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Far-field land-surface material: per-cell linear BRDF coefficients (RossThick-LiSparse kernels, per render channel) from the community mixture; area-weighted pyramid | Outside the US: global potential natural vegetation biomes (Hengl et al. 2018, 1 km). US: BpS-derived fields aggregated | Same material at finer levels; at about 28 km the BpS 30 m fields become resolved |
| B1 (200 to 10 km) | Same material, now spatially resolving communities, ecotones and aspect contrast; forests are a material ("canopy BRDF with prefiltered shadowing", ARCHITECTURE section 3) | Community fields (BpS downscaled on terrain, succession mosaic) | Tree placement class activates at about 10 km: instances exist (counts, realized cover) before trees-* draw them |
| B2 (10 to 1 km) | Forest is the stand material (this layer's material with the tree stratum, plus a per-crown contrast term; ADR 0010 Amendment 1 point 3); at about 1 km trees hand off tree by tree, by hash, to the plant layers' per-tree representations, and the material keeps the residual (understory, ground, trees not yet explicit) | Tree instances (level 22 placement) and realized-cover pages | Shrub placement class activates at about 1.5 km |
| B3 (1 km to 100 m) | Residual material minus shrubs as shrubs appear (`shrubs`); clump class (bunchgrass, forbs) activates at about 400 m | Shrub instances (level 24), clump instances (level 26) | Grass appears as density field then blades (`grass`), driven by ecology's herb fields |
| B4 (100 to 1 m) | Instances for all placed classes; turf and tiller fields for mat-forming herbs (alpine sedge turf) that `grass` fills with its own blade or tiller keys | Fields and instances | **B4 to B5:** ecology stops. The approached plant keeps its `ObjectKey`; parts are the plant layer's `PartKey`s |

## Statistics flow: how the orbit view equals the plants at your feet (normative)

The consistency contract ([ARCHITECTURE section 4](../../docs/ARCHITECTURE.md), ADR 0002 point 4) for vegetation is: *the cover and colour of a cell seen from far away equal the aggregate of the individual plants inside it seen up close*. The "meadow at B2 is grass at B4" rule follows if both views are computed from one set of statistics in one direction.

**Down (definition).** There is one source of truth per point: the **community state** (community mixture, succession class, stand age), computed absolutely from (key, data) at any level. Everything else is derived from it, never stored independently:

```
data (BpS, ecosite/SSURGO, climate, un-humaned terrain)
 -> community state            (fields, levels 18 to 21, integer)
 -> stratum statistics          cover per stratum, height, LAI, species weights, phenology
 -> placement-class density     via the cover-density inversion (rule 2)
 -> instances                   procgen-core placement at the class's fixed level (rule 3)
 -> plant layers                geometry honouring each instance's target height and crown
```

**Up (aggregation).**

1. **Fractions are linear, so pyramids of fractions are exact.** Cover per stratum, species weights and densities are stored as area fractions or areal densities; a coarser level is the area-weighted mean of its children (cell areas differ up to 2.09x across a face, `planet-shape`), the same rule `terrain` uses for heights.
2. **Cover-density inversion.** For a placement class with crown areas A drawn from the species-age distribution, expected cover of a Boolean (Poisson) arrangement is C = 1 - exp(-lambda E[A]), so lambda = -ln(1 - C) / E[A] (standard stochastic geometry; Chiu, Stoyan, Kendall and Mecke, *Stochastic Geometry and its Applications*, 3rd ed. 2013). Example: 20% sagebrush cover with mean crown area 0.5 m^2 needs 0.45 plants per m^2. procgen-core's jittered grid is more regular than Poisson (less overlap, more cover per plant), so the inversion uses a correction table measured on the actual placement (`ecology-0006`), not the Poisson formula alone.
3. **Instances honour their targets.** Each instance carries a target height and crown radius. A plant layer's rendered crown projected area must be within 5% of the target (`ecology/crown_area_contract_err`), or the cover contract cannot hold however good the placement is. Grown trees (`world-state`) replace the target with their `Summary`.
4. **Realized below `L_real`, expected above.** For each placement class, `L_real(class)` is the finest level whose cells hold, in expectation, at least 4,500 instances (2 sigma under 1 percentage point; "Realization noise" above). From the placement level up to `L_real`, ecology builds **realized-aggregate pages** by summing the crown areas and species of the instances actually placed (pure function of keys, so it costs a GPU pass over the candidates, about 4^6 placement cells x 4 candidates = 16,384 evaluations per level-16 tree page, and is cached). Above `L_real` the field's expectation is used. The far-field material at a cell reads realized cover where it exists, so a cell whose three trees happen to be large is darker from 5 km too, and nothing jumps when they appear.
5. **Appearance is derived, never fitted.** The far-field BRDF of a community state is **baked from renders of the near-field generators** of that state (offline per community, succession class, cover bin and phenology bin; `ecology-0008`), with an analytic geometric-optical model (Li-Strahler type) as the M2 placeholder. It is never fitted to satellite reflectance directly: a far field tuned to MODIS while the plants at B4 aggregate to something else would pass the reflectance metric and break the contract. Satellite data instead judges the near-field inputs (cover, leaf and soil reflectance, phenology) through the derived far field (Validation below).
6. **Linear BRDF keeps the pyramid exact.** RossThick-LiSparse is linear in its three coefficients, so the area-weighted mean of child coefficients is exactly the coefficients of the area-weighted mean BRDF. The material pyramid therefore satisfies the contract by construction; only the bake (rule 5) and terrain-slope effects (owned by `terrain` and `lighting-gi`) can break it.
7. **No double counting at handoffs.** Bakes are stored per stratum set: `full`, `minus trees`, `minus trees and shrubs`, `minus trees, shrubs and clumps` (strata become explicit in that order, B2 to B4). While a stratum cross-fades from material to instances (its plant layer publishes `band_blend` per cell), the material blends between the two bakes with the same weight, and the ground term switches from statistical shadowing to shadows cast by `lighting-gi`. The bench measures the luma step across each switch (`ecology/handoff_luma_step`).
8. **World-state edits fold up.** Removed, spawned and grown plants change realized pages through `EventView` (`world-state` "Consistency"); a grown tree contributes its `Summary` crown, not the recipe's.

## Community state and placement (normative)

1. **Community fields.** At the data level the community is the BpS class (30 m). Below it, a **downscaling model** assigns each cell a mixture of at most two communities with an integer weight, from terrain-conditioned predictors (aspect-driven insolation, topographic wetness from the un-humaned DEM, elevation relative to local cold-air pooling, soil depth and texture from SSURGO, climate water balance). The model is trained so that the dominant class aggregated to 30 m reproduces the BpS map (`ecology/bps_agreement_30m` >= 90%), while boundaries inside a 30 m pixel follow the lidar terrain (a north-facing gully 10 m wide is forest) instead of the pixel grid. Hard 30 m staircases would be visible from about 30 km inward.
2. **Ecosites refine composition, BpS sets structure.** Within a BpS, SSURGO map-unit components link to NRCS Ecological Site Descriptions, whose reference state gives species composition (annual production or foliar cover by species, with ranges). BpS succession classes give cover and height. Where SSURGO has no ecosite (for example "Urban land" components), the nearest natural map unit on the same landform and parent material is used (Un-humaning).
3. **Succession mosaic and age.** Each cell has a succession class and a stand age (years since the last stand-replacing disturbance). M2: a deterministic patch field (integer-thresholded multi-octave noise with patch size per fire regime) whose class proportions per BpS match the BpS model's reference percentages (`ecology/succession_prop_err`). Later: an offline deterministic fire-succession simulation in the pipeline, seeded by `world_seed`, so patch shapes follow terrain and fire spread. Individual ages are stand age minus a hashed establishment lag, uneven-aged where the BpS class says so.
4. **Placement classes** (each its own u16 id, fixed placement level and `placement_version`):

| Class | Plants | Level (cell) | Candidates | Max density | Active from (about) |
|---|---|---|---|---|---|
| `ecology.clone` | clonal genets (aspen, Gambel oak, willow thickets); a ramet is a tree or shrub instance inside the genet's footprint and carries the genet's key | 18 (35 m) | 1 (S14: p = 0.35) | 1 per cell (about 8 per ha) | whenever its ramets' class is active |
| `ecology.tree` | every plant of a tree species, seedling to snag (krummholz is a tree with a krummholz form) | 22 (2.2 m) | 4 | 0.83 per m^2 (8,300 per ha) | 10 km |
| `ecology.shrub` | every plant of a shrub or tall-forb species | 24 (0.55 m) | 4 | 13 per m^2 | 1.5 km |
| `ecology.clump` | bunchgrass tussocks, forbs, cushion plants | 26 (0.14 m) | 4 | 213 per m^2 | 400 m |
| field only | mat-forming turf, rhizomatous grass, sedge tillers | none (field) | n/a | n/a | `grass` decides |

   Class membership follows the species' growth form, never the plant's current height, so a growing plant never changes key (ADR 0012 point 2). An instance is `ObjectKey { cell: its class cell, layer: class id, index }`. Species are drawn per instance from the stratum's integer cumulative weights. Placement order is clone, tree, shrub, clump: a candidate inside the stem exclusion radius of an instance of an earlier class is rejected (evaluated by recomputing the earlier class's candidates in the 3x3 neighbourhood, which is pure and needs no parent payload).

5. **Integer decisions only.** Every field that drives a discrete decision (survival, species, class rejection, age class) is integer: pages store integers, interpolation uses integer weights from the finest-unit offset bits, and survival is procgen-core's existing `survives_q(s, t24)` against a per-candidate threshold `t24` that this layer publishes per placement cell. `t24` is computed in integers from integer page values: pages at levels 18 to 21 store expected plants per cell (already area-weighted), and a child takes exactly one quarter per level, so no float cell area enters a threshold. No float field is thresholded, so CPU and GPU agree bit for bit and procgen-core open question 3 does not arise for this layer. No `survives_q32` is needed (ADR 0012 point 4: 24-bit resolution keeps quantization under 1% of p down to 0.05 trees per ha; Q16 plants per m^2 would floor at 0.15 per ha).
6. **Appearance seeds are not placement seeds.** Plant layers seed per-instance morphology with `seed4(object words, <their own layer id>, stream)`. Their `generator_version` bumps change how a plant looks, never where it stands or what species it is; ecology's `placement_version` per class changes positions and identities and is bumped rarely, in a PR that re-records goldens and lists the bookmarks it breaks.

## Land surface colour from orbit (normative)

Ecology composes the **far-field land surface** for B0 to B2 in the material resolve pass:

```
BRF(band, sun, view) = (1 - s_vis) * BRF_land(band, sun, view) + s_vis * BRF_snow(band, sun, view)
BRF_land            = sum over kernels k of f_k(cell, band) * K_k(sun, view)        RossThick-LiSparse
f_k(cell, band)     = sum over communities c of w_c * Bake_k(c, succession, cover bin, phenology, stratum set)
                      with the bare-ground term using soil and rock reflectance at that cell
s_vis               = snow fraction (snow-ice) * (1 - canopy cover projected at the view angle)
```

- **Components:** vegetation strata from the bake; bare soil and crust from `soil` (placeholder: SSURGO surface-horizon colour where populated, UNVERIFIED coverage, else a texture-class table); rock from `geology` (placeholder: the terrain roughness class, `rock` where talus or outcrop); water pixels are masked and drawn by the water layers.
- **Channels:** linear render RGB, plus a near-infrared channel that is computed in the bake and the validation renders but never shaded, so NDVI can be compared with satellite data.
- **Sky light** uses the closed-form white-sky (bihemispherical) albedo of the kernels (Lucht et al. 2000), directional sun the black-sky BRF.
- **Global coverage.** Outside the US the community is the Hengl PNV biome with biome-level bakes; the BpS-to-PNV seam is blended over 20 km and checked as a consistency case. The whole Earth disk at B0 must be natural, everywhere.

## Un-humaning (normative)

1. **Present-day vegetation is never an input.** LANDFIRE EVT/EVC/EVH, NLCD land cover, NAIP, Landsat, Sentinel-2 and MODIS are evaluation data only (README principle 3); they select analog pixels and test the result. Inputs are potential vegetation (BpS, ESD reference states, PNV) and the physical environment.
2. **Farmland and city get their BpS community.** BpS is a potential map and is expected to carry a natural class under developed and cultivated land (to be confirmed by sampling, `ecology-0003`). Where it does not, the downscaling model predicts from environment alone. **Implemented (`ecology-0009`, `tools/bps_envelope.py`, field v2):** BpS under the city partly reads present woody cover, so woody communities (Hardwood, Conifer, Hardwood-Conifer, Riparian, Gambel oak, mountain mahogany, foothill shrubland) on developed or cultivated land, and upland woody ones on NLCD wetland, are tested against their natural envelope: upland woody elevation >= the 1% quantile of their natural non-wetland pixels (Gambel oak 1098: 1,441.5 m), riparian distance to a 2 km^2 D8 channel <= the 99% quantile. Outside it (50.6 km^2, 4.4% of human land; 34.5 km^2 of oak 1098) the community comes from a joint-bilateral vote of non-flagged neighbours (500 m Gaussian, 1.5 km radius, environment similarity) over communities whose envelope holds there. Non-woody communities are not tested: their natural low range was developed (only 196 of 802 km^2 of Montane Sagebrush Steppe is still natural), so an envelope from surviving natural pixels would reject the valley floor.
3. **Soils under cities.** SSURGO "Urban land", "Pits" and "Dumps" components carry no ecosite. Fill from the nearest natural map unit with the same geologic deposit (Lake Bonneville silt, shoreline gravel, deltas) and landform, recorded per cell in a provenance page.
4. **Natural water.** Wetness predictors come from the un-humaned DEM and hydrology (`data-pipeline`): no canals, diversions or reservoirs; Jordan River marshes and spring wetlands along the Wasatch Fault come back, irrigated fields go dry.
5. **No introduced species.** The species tables contain only natives; research 03's exclusion list (cheatgrass, invasive Phragmites, Russian olive, tamarisk, Russian thistle, halogeton, smooth brome, dandelion, ...) is a test (`ecology/introduced_species_count` = 0).

## Validation against measured reflectance (normative)

- **Epoch-matched sources.** Landsat Collection 2 Level-2 surface reflectance covers the whole 1991 to 2020 epoch at 30 m (TM from 1984, ETM+ from 1999, OLI from 2013; public domain, USGS). MODIS MCD43A4 v6.1 Nadir BRDF-Adjusted Reflectance (500 m daily from 2000-02-24) and MCD43A1 kernel coefficients cover 2000 to 2020 and are distributed by LP DAAC without restriction on use, sale or redistribution (citation requested). Sentinel-2 L2A (10 m, Copernicus free and open licence with attribution "contains modified Copernicus Sentinel data") only covers 2015 to 2020 of the epoch; used for 10 m texture statistics, not for epoch means. GEDI L2A/L2B canopy height and cover (2019 onward) and LANDFIRE EVC/EVH for structure.
- **Natural analog pixels.** A pixel enters the reference set only if it was never developed or cultivated in Annual NLCD 1985 to 2020, its LANDFIRE EVT is a native type consistent with its BpS, it is not an invasive annual grass or exotic class, and it is outside fire perimeters of the previous 10 years (MTBS). References are stratified by community, succession class proxy (EVC/EVH), elevation band and aspect. Un-humaned cells (city, farm) are judged against analogs of their stratum elsewhere, since their own pixels show the city.
- **Known bias, stated not hidden.** Present "natural" pixels are not 1800 to 1840 vegetation: 150 years of grazing and fire suppression mean more sagebrush and juniper, denser forests, less grass in steppe. The references are the least-modified present analogs; agreement better than this bias is not meaningful, and a mismatch in the expected direction (engine grassier than the steppe analogs) is acceptable. Quantifying it is an open question.
- **What is compared.** The bench renders an orthographic nadir view with the atmosphere off and the sun at the composite's local-noon zenith angle, outputting black-sky BRF per pixel in R, G, B and the NIR validation channel. That is the definition of NBAR, so the comparison is like for like apart from band shape (render RGB primaries vs MODIS bands 3, 4, 1); the band-mapping error is measured once from spectral libraries and reported with every result. Composites are per day-of-year window and snow-free, matching the render's `SimTime`.
- **Held out.** Reference regions are split into public and held-out sets by whole region (not by pixel), per bench anti-gaming rules; agents see held-out results as pass or fail only. References live under `bench/references/`, never read by the engine.

## Inputs

| Data | Use | Licence (re-check at download, record in the STAC item) |
|---|---|---|
| LANDFIRE BpS (LF 2020, 30 m) and BpS models | Community map; succession classes, reference proportions, fire regimes | USGS states LANDFIRE products are for the most part public domain; per-dataset metadata to confirm ([USGS data catalog](https://data.usgs.gov/datacatalog/data/USGS:64bead9bd34e70357a31c52a)) |
| NRCS SSURGO / gSSURGO / gNATSGO | Soil depth, texture, available water, ecosite ids | Public domain |
| NRCS Ecological Site Descriptions (EDIT), MLRA 028A and 047 | Reference-state species composition | Public domain. EDIT returned 503 throughout 2026-12-11; `ecology-0003` uses SSURGO `coeplants.rangeprod` (ESD reference production by species, via Soil Data Access) instead |
| USFS FIA DataMart (Utah), BLM AIM Terrestrial (TerrADat + LMF species indicators) | Forest and rangeland plot composition and tree sizes (`ecology-0003` composition and baselines) | Public domain (US Government works) |
| Kew WCVP v16; FIA REF_PLANT_DICTIONARY (copy of USDA PLANTS nativity) | Native vs introduced status in Utah | WCVP CC BY 3.0 (attribution: Govaerts et al., WCVP, RBG Kew); PLANTS public domain |
| Climate normals 1991 to 2020 | Water balance, growing degree days, phenology | `open`: Daymet V4 (1 km, compute the normals; licence UNVERIFIED, citation required) or TerraClimate (4 km, CC0 per research 03, UNVERIFIED). `research`: PRISM 800 m (free with attribution; PRISM's terms restrict commercial use of some products; current terms not verified, so `research` until checked) |
| Hengl et al. 2018 potential natural vegetation | Global biomes outside the US | CC BY 4.0 |
| Un-humaned terrain derivatives (`data-pipeline`, `terrain`) | Slope, aspect, insolation, wetness, flow | Derived |
| Human-footprint mask (`data-pipeline-0007`) | Where un-humaning applies; analog exclusion | Derived (NLCD public domain) |
| Spectral libraries (USGS splib07), PROSPECT parameters | Leaf, litter, soil placeholder reflectance for bakes | Public domain (splib07) |
| Evaluation only: Landsat C2 L2, MODIS MCD43A1/A4 v6.1, MOD13Q1, Sentinel-2 L2A, GEDI, LANDFIRE EVT/EVC/EVH, Annual NLCD, MTBS, NAIP, FIA, BLM AIM | Reference sets under `bench/references/` | Public domain or free and open (Sentinel: attribution); FIA plot coordinates are perturbed (up to about 1 mile) and some private plots swapped, so FIA is compared per community, never per location |

Other layers: `terrain` height, slope, aspect at the placement level; `procgen-core` keys, seeds, `candidates`, `survives_q`, `placement_version`; `world-state` `EventView`; later `soil`, `geology`, `snow-ice`, water masks (each needs its contract, ADR where shared); plant layers publish `band_blend` per cell and honour instance targets.

## Outputs (contract)

Crate `stw-ecology` (CPU reference, f64 where continuous) and a Slang module with identical integer semantics.

```text
// community state, absolute in (key, data); integer
struct CommunityState { ids: [u16; 2], w0_q8: u8, succession: u8, stand_age_yr: u16 }
fn community_at(p: LatticePoint, level: u8) -> CommunityState

// stratum statistics; Q16 fractions of ground area, sum <= 65536 (water and snow excluded)
enum Stratum { Tree, TallShrub, Shrub, Herb, Litter, Crust, BareSoil, Rock }
fn stratum_cover(p: LatticePoint, level: u8) -> [u16; 8]
fn stratum_height_mm(p, level, s: Stratum) -> (mean: u16, sd: u16)
fn species_weights(state: CommunityState, class: PlacementClass) -> &[(SpeciesId, u16)]   // cumulative, integer
fn class_t24(cell: CellKey /* at the class level */, class: PlacementClass) -> u32   // per-candidate threshold for procgen-core survives_q (ADR 0012)
fn phenology(species: SpeciesId, doy: u16, climate_cell: u32) -> Phen { green_q8, cured_q8, flower_q8, leaf_off_q8 }

// instances (GPU pool, 32 B each; CPU iterator with the same content)
struct PlantInstance {
  key: [u32; 5],            // ObjectKey words: w0, i, j, class id, index
  offset: u32,              // dI | dJ << 16, finest units inside the class cell (class levels >= 16)
  species: u16, renderer: u16,   // renderer = plant layer id that draws this species
  age_yr: u16, height_mm: u16,  // u16 mm covers 65 m
  crown_r_mm: u16, flags: u16   // flags: grown (world-state), spawned, suppressed-by-event, ...
}
fn instances(cell: CellKey /* at the class level */, class: PlacementClass) -> impl Iterator<PlantInstance>

// aggregates for coarse views and other layers
fn realized_cover(k: CellKey) -> Option<[u16; 8]>           // levels from placement level up to L_real(class)
fn canopy_gap_fraction(k: CellKey, view_zenith_brad: u32) -> u16   // for snow-ice
fn farfield_brdf(k: CellKey, stratum_set: u8, doy: u16) -> [[f16; 3]; 4]   // (f_iso, f_vol, f_geo) x (R, G, B, NIR)
// GPU: far-field material function registered with render-core's material resolve for terrain pixels at B0 to B2
```

Guarantees:

1. All integer outputs (community state, cover, densities, instances, species, ages) are bit-identical on CPU and GPU and across machines for a given (world_seed, data build, `placement_version`s, `generator_version[ecology]`).
2. Instances never move, appear, disappear or change species when the view refines; coarser views thin by hash order (procgen-core). `ObjectKey`s are stable across `generator_version[ecology]` bumps that do not touch placement; they change only with that class's `placement_version`.
3. Over any cell at or above `L_real`, aggregated instance cover equals `stratum_cover` within 1 percentage point (2 sigma); below `L_real`, `realized_cover` equals the instances exactly.
4. `farfield_brdf` pyramids are area-weighted means; a stratum's material contribution and its instances never both render at full weight.
5. With an empty world-state view, output is the pure base world; with events, realized pages include removed, spawned and grown plants.
6. No present-day vegetation data and no introduced species anywhere in the outputs.

### Published today: clones, season, land cover, state words

What other layers use besides `CommunityField`, as the code stands (2026-12-25). Changing anything listed here needs the named users in the same change.

**Aspen clones** (`src/clones.rs`, GPU twin `shaders/clones.slang`, [ADR 0113](../../docs/decisions/0113-aspen-clones.md), Proposed). Points are finest-lattice cells `(face, i, j)`, level 32. Integers only; a unit test compiles the Slang text as C++ and compares 20,000 points. The Slang file needs `pcg4d` (`procgen.slang`) included first.

| Item | Gives | Used by |
|---|---|---|
| `clone_at(face, i, j)` | The clone's trait word, and whether it holds a closed grove (200 of 256 clones) or a glade. Rust returns `Clone { traits, grove }`, Slang `uint2(traits, 0 or 1)` | `trees-broadleaf` (`place.rs`: which stems stand), `trees-conifer` stand (`aspen_far.slang`: groves beyond the drawn trees) |
| `aspen_edge(face, i, j, share)` | Whether the point counts as aspen, given the aspen share of the community mixture in 255ths. Never below 64, always from 191; between them noise draws the edge. It turns the soft ecotone into a crisp one | the same two, and `grass` (`lib.rs`: the grove floor follows the trees) |
| `clones::groves_on()` | Whether aspen, canyon maple, water birch and chokecherry are planted at all. `STW_ASPEN` is read once per process; the default is set here and nowhere else | `trees-broadleaf`, `trees-conifer` stand, `grass`, `apps/stw` (loads the `dive/` crop too) |

Trait word: bits 0 to 7 phenology, 8 to 15 autumn hue, 16 to 23 stand age (stem height in `trees-broadleaf`), 24 to 31 meant for stem density, today used only as light and dark clones in `aspen_far.slang`.

What may not change alone:
- The lattice, the noise, the salt and the grove share: near stems, far patch and grass floor would show different groves (hard rule 4). The share is also typed as `200u` in `clones.slang` and as `0.78` in `aspen_far.slang`.
- Trait bits 0 to 15: `trees-broadleaf` copies them into the low half of a stem's appearance seed, and its shader passes that seed to `leaf_season`.
- `clone_noise` streams 1 to 6 belong to the clones. `aspen_far.slang` calls the same function with 11 and 12 for crown texture.
- The users find aspen communities by the text "Aspen Forest" in `Community::name`, so that name is part of the contract.

**Leaf season** (`shaders/season.slang`, ADR 0113; autumn from `shaders/autumn.slang`, proposed [ADR 0130](../../docs/decisions/0130-autumn-phenology.md)). `leaf_season(traits, doy, kind, elevation_m)` returns `Season`: `keep` (share of leaves on the tree), `fresh` (1 new, 0 mature), `turned` (0 green, 1 full colour), `refl` and `trans` (one leaf in full colour, linear Rec.709). `doy` is the day of year. `elevation_m` moves the autumn turn day only; leaf-out is an estimate for about 2,500 m at every elevation. `kind`: 0 aspen, 1 maple, anything else birch and cherry. Used by `trees-broadleaf` (`aspen.slang`, per leaf, with `species - SP_ASPEN` as `kind`, so the species order aspen, maple, birch, cherry is fixed) and the `trees-conifer` stand (`aspen_far.slang`, per pixel). Both must see the same dates and colours, or a grove changes season where the drawn stems end. `leaf_season` has no CPU twin; the autumn functions under it do (`src/phenology.rs`).

**Autumn for other layers** (`src/phenology.rs`, `src/season.rs`, `shaders/autumn_leaf.slang`, proposed [ADR 0130](../../docs/decisions/0130-autumn-phenology.md)).
- `phenology::Kind`: the seven plant groups with an autumn of their own, numbered as `AUT_*` in `autumn.slang` (0 none, 1 aspen, 2 maple, 3 oak, 4 mountain stream, 5 valley stream, 6 herb). The numbers are shared with the shaders. `phenology::community_kinds(id) -> [f32; 7]`: their shares in community `id`, summing to 1, kind 0 the rest. Used by `shrubs`.
- `season::SEASON_CANOPY` (`season.canopy`) and `season::SEASON_GROUND` (`season.ground`), both Rgba16Float at render size, written by `season.surface` after geology and before shrubs. Canopy: rgb colour of the turned share of the broadleaf canopy, a share still green. Ground: rgb factor on terrain's summer albedo, a plant group and days since its turn (`autumn_pack`). Neutral outside `phenology::AUTUMN` (days 234 to 335). Used by `shrubs` and the `trees-conifer` stand.
- `autumn_leaf.slang`: `autumn_leaf(kind, doy, elevation_m, plant, hue, bough, leaf) -> AutumnLeaf`, one leaf of a plant drawn leaf by leaf: `on` (still on the plant), `turned` (0 to 1), `refl` and `trans` (linear). `plant`, `hue` and `leaf` are uniform numbers from the plant's and leaf's hash. Used by `shrubs` and `trees-broadleaf`.

**Page files** (`src/pages.rs`). `PageSet { level, words, keys, data }`: the pages of one level of a baked field, `keys` sorted by (face, pi, pj), 64 x 64 cells of `words` u32 each. `read(path)`, `cell(face, i, j)` (none if no page holds it), `merge(other)` (adds missing pages, same level and layout). Used by `materials` and the `trees-conifer` stand's tests.

**Land cover of open ground** (`src/landcover.rs`, [ADR 0103](../../docs/decisions/0103-standing-steppe.md), Proposed). `LandCover` is one RGBA8 texel per level-18 cell (about 35 m), row major from cell `origin` on `face`: shrub cover, moisture, salt, and the share of the cell that is steppe, each 0 to 255 for 0 to 1. Shrub cover, moisture and salt are shares of the whole cell, not of its steppe part. Forest, chaparral, alpine ground, rock, water and no data are 0 in all four; Gambel oak counts as steppe (the grass between its clumps). `landcover::Wet` is a point of a channel in level-18 cell coordinates with the reach in cells of the ground it waters (Gaussian falloff). The shares per community are estimates, not plot data. Used by `materials` (plant densities in `steppe.rs`, colour in `include/steppe.slang`): the channel order and the whole-cell meaning may not change without it. How `materials` obtains it today is not part of the contract: it opens this layer's page file itself ([ecology-0011](../../tasks/ecology/0011-load-chosen-levels.md)) and reads the river before it gets its natural course ([materials-0011](../../tasks/materials/0011-steppe-takes-the-loaded-river.md)).

**State words** (`src/field.rs`). `CommunityField::state_word(face, i, j, level)` returns the packed word described under Implementation status; `unpack_state` splits it into `(id0, id1, w0)`. Word ids from `W_WATER` (1022) up are not communities: water, then 1023 for no data. Test `id >= W_WATER` before using an id as a row of a per-community table. Used by `shrubs` (`near.rs`) and the `trees-conifer` stand (`map.rs`); the Slang twin is `ECO_W_WATER` in `ecology.slang`. These are word ids: `CommunityState` has `WATER` and `NO_DATA` instead.

### Implementation status (`ecology-0005`, 2026-12-11)

Implemented: `CommunityState`, `community_at`, `Stratum`, `stratum_cover` (CPU, `src/field.rs`), the same two queries in Slang (`shaders/ecology.slang`, bindings 0 to 4, integer only) and the GPU buffers (`src/gpu.rs`, `GpuField::build`). `succession` and `stand_age_yr` are returned unset (`0xFF`, `0xFFFF`) until `ecology-0007`. `stratum_cover` uses a placeholder table (`data/community_ids.csv`, upper-lifeform cover midpoint weighted by BpS reference percentages; lower strata 0) until the stratum bake replaces it. `class_t24` and `species_weights` are `ecology-0006`.

- **Field versions.** v2 (`ecology-0009`, `CommunityField::default_dir()`): built from `envelope/cls30_unhumaned.npy` (`STW_FIELD_VERSION=v2 STW_FIELD_CLS30=...`); v1: raw BpS, kept on disk until consumers have switched. Both have `dive/` (lidar area) and `valley/` (8 km box around the Valley View, `broadleaf-crop ... 8000`) crops.
- **Field.** Built offline by `tools/build_field.py` (pod, 370 s with cached predictors) into `$STW_DATA/derived/ecology/field/v1/` (`S<level>.pages` state 12 to 21, `C<level>.pages` cover 12 to 20; `dive/` is the crop to the lidar area, 180 MB). Page format `STWEPG01`: header (level, pages, 64, words per cell), sorted (face, page i, page j) directory, then 64 x 64 cells per page (j major).
- **State word.** `id0 | id1 << 10 | w0 << 20` with `w0` in 128..255 (share of `id0` in 255ths of the top two). Pure cells are canonical: `w0 = 255` implies `id1 = id0`. Ids index `data/community_ids.csv`; word ids 1022 (water) and 1023 (no data) appear in the API as `WATER = 0xFFFE` and `NO_DATA = 0xFFFF`.
- **Downscaling.** Level-21 leaf (4.2 m) probabilities are a Gaussian-weighted share of the 4 x 4 nearest BpS pixel centres (sigma 0.5 px), times a joint-bilateral terrain weight exp(-d^2 / 2 tau^2), tau 4, on elevation, heat load (McCune and Keon 2002), TPI 300 m and TWI, each in units of its RMS fine-minus-coarse difference. Predictors from 1 m lidar where terrain-0005 has it, else 3DEP 1/3" (bare earth; Copernicus is a DSM and carries present canopy, so it is not used). Picked by training-tile boundary accuracy in a 90 m to 30 m scale-transfer test. The terrain term ties smoothing alone there (74.18% vs 74.16% on boundaries; stronger terrain weights lose up to 2.2 pp), so sub-30 m edges round the BpS staircase but do not yet follow terrain; see Open question 10.
- **Pyramid.** Coarse state = top two exact leaf-area fractions (unit-sphere cell areas, which match WGS84 sibling weights to 3.5e-7), ties to the lower id. Coarse cover = round-half-up area-weighted mean of the valid children's cover. Above level 21, a query blends the 4 nearest leaf centres with 8-bit bilinear weights (integer; ties to the lower id), so level 22 to 24 boundaries are smooth and agree with level 21 where neighbours agree.

## Budgets

ARCHITECTURE section 6 has no ecology line; ecology takes slices of two shared lines. The worst point for ecology's material (B1 to B2, far field fills the screen) is not the worst point for its placement (near ground, 447 m/s at 100 m); both are stated.

- **GPU time, generation (shared 1.5 ms line):** `ecology.place` and realized-page updates **<= 0.25 ms** p99 on `stress-1000mph-100m`. Basis: Horizon Zero Dawn places 500+ asset types at about 250 us average GPU (research 02 section 4); a candidate costs about two `seed4` (procgen-core measured 1.3 x 10^11 per second aggregate) plus 3 to 4 integer page fetches; 10^6 new candidates per frame is an estimate of about 0.05 to 0.1 ms. To be measured (`ecology-0006`). With terrain at 0.3 ms this leaves 0.95 ms for plant geometry generation.
- **GPU time, material resolve (shared 1.5 ms line):** `ecology.farfield` **<= 0.30 ms** p99 on `dive-orbit-to-grass` B1 to B2 frames: per pixel 2 community fetches, 4 coefficient fetches, kernel evaluation for sun and sky. Near the ground it covers few pixels (target <= 0.1 ms there). The clouds split (0.9 ms freed below 1 km) is not claimed by ecology; it belongs to the plant geometry layers.
- **Total:** <= 0.55 ms at its worst point.
- **CPU:** no per-frame work beyond what `streaming` does for its pages.
- **VRAM:** <= 160 MB: community and stratum pages near the camera 96 MB, instance pool 48 MB (1.5 M instances x 32 B), realized-aggregate and BRDF pages plus species, bake and phenology tables 16 MB.
- **Disk:** engine pages <= 4 GB (Salt Lake Valley fields at level 21 over about 3,000 km^2 are about 1.2 GB raw; global PNV and tables are small); raw inputs <= 15 GB under `$STW_DATA/raw`; evaluation references count against the bench budget, not this one.
- **Offline:** bakes and the fire-succession simulation run in the pipeline, never at frame time.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `ecology/reflectance_err` (data accuracy) | `ecology-ortho` (new: orthographic nadir black-sky BRF renders, atmosphere off, over public and held-out analog regions, July to August snow-free composites): median over communities of abs(engine - MCD43A4 NBAR) per channel, at 500 m | <= 0.02 absolute reflectance or 10% relative, whichever is larger, in R, G, B; NDVI within 0.05 | not measured |
| `ecology/reflectance_hist_emd` (data accuracy) | `ecology-ortho` at 30 m vs Landsat C2 L2 composites 1991 to 2020: per-community distance between pixel distributions (captures patchiness, not just the mean) | below the year-to-year EMD of the reference itself | not measured |
| `ecology/cover_err_pp` (data accuracy) | `ecology-ortho` aggregation: tree canopy cover per community and succession class vs BpS model descriptions and analog LANDFIRE EVC / GEDI cover | abs(mean error) <= 5 percentage points per community | not measured |
| `ecology/succession_prop_err` (data accuracy) | landscape tally over the AOI per BpS | <= 5 percentage points per class vs BpS reference percentages | not measured |
| `ecology/bps_agreement_30m` (input fidelity) | dominant community aggregated to 30 m vs BpS over the AOI, held-out 100 x 100 px tiles (30%, sha256-chosen) | >= 90% | 99.74% (2026-12-11, 1.07 M held-out pixels; `ecology-0005`) |
| `ecology/composition_bc_ratio` (data accuracy) | per community: Bray-Curtis between placed species composition (relative cover; density and basal area for trees) and FIA (forest) or ESD reference / BLM AIM (rangeland) plots, divided by the plot-to-plot Bray-Curtis within the same community | <= 1.1 (the engine is about as similar to plots as plots are to each other) | not measured |
| `ecology/size_ks_ratio` (data accuracy, age structure) | tree height and DBH distributions per forest community vs FIA and GEDI RH98, divided by the plot-to-plot KS distance | <= 1.1 | not measured |
| `ecology/aggregate_cover_err` (consistency contract) | `ecology-zoom` (new: B1 to B4 zoom over sagebrush steppe, aspen-conifer and alpine turf patches) plus 10^4 random cells: instance crowns rasterized at 10 cm vs `stratum_cover` | <= 1 pp at and above `L_real`; exact below | not measured |
| `ecology/handoff_luma_step` (consistency contract) | `ecology-zoom`, `dive-orbit-to-grass`: mean luma over a patch on the frames where each stratum switches from material to instances, S7 method | <= 0.5 levels (8-bit) per switch; cumulative drift tracked | not measured |
| `ecology/crown_area_contract_err` (contract) | per plant layer: rendered projected crown area vs instance target | <= 5% | not measured |
| `ecology/placement_moves` and `ecology/placement_hash_mismatch` (determinism) | `procgen-placement-zoom` with ecology classes; CPU vs GPU on 10^6 candidates | 0 and 0 | not measured |
| `valley-view/forward_community_share` | [Millcreek sector](tools/valley_view.py), 30 m cell centers | Habitat diagnostic only | Steppe in first 300 m, 43 of 55 raw and 55 of 55 in field v2 |
| `ecology/woody_out_of_envelope_share` (un-humaning) | AOI share of valid 30 m pixels holding a woody community outside its natural envelope (`tools/bps_envelope.py`) | 0 | 0 in field v2 (raw BpS 1.43% of the AOI, 4.37% of developed and cultivated land; Valley View 2 km disc 2.43%, 10 km disc 8.23%; 2026-12-11) |
| `ecology/unhumaned_leak` and `ecology/introduced_species_count` (hygiene) | every output cell in the human-footprint mask; every species table | 0 cells whose community traces to present land cover; 0 introduced species | leak: not measured; introduced species in `data/composition.csv`: 0 (2026-12-11) |
| `ecology/community_table_coverage` (input completeness) | AOI land area whose BpS model has succession classes and a native composition from data (ESD production, FIA, AIM; barren and snow count as resolved) | >= 95% | 100.0% (2026-12-11; unresolved: 0.01 km^2 of two chaparral models) |
| `ecology/phenology_doy_err` (data accuracy, M3) | green-up and senescence dates per community vs MOD13Q1 2000 to 2020 analog curves | <= 10 days | not measured |
| `perf/ecology_ms_p99` (performance) | `stress-1000mph-100m` (place), `dive-orbit-to-grass` B1 to B2 (material) | <= 0.25 ms and <= 0.30 ms | not measured |

## Reference material for evaluation

- LANDFIRE BpS models and descriptions; LANDFIRE EVT/EVC/EVH; LANDFIRE PQCA plan (map accuracy).
- NRCS EDIT ecological site descriptions for MLRA 028A and 047 (example R028AY025UT, Wet Saline Meadow).
- USFS FIA DataMart (Utah plots; perturbed coordinates), BLM AIM terrestrial plots (line-point intercept cover by species).
- MODIS MCD43A1/A4 v6.1 (Schaaf and Wang, LP DAAC), MOD13Q1; Landsat Collection 2 Level-2; Sentinel-2 L2A; HLS; NAIP (crown counts at B2 to B3); GEDI L2A/L2B; Meta/WRI 1 m and Lang et al. 2023 10 m canopy height (CC BY 4.0).
- Lucht, Schaaf and Strahler 2000; Schaaf et al. 2002 (kernel BRDF). Li and Strahler 1992 geometric-optical models (for the placeholder bake). Jacquemoud and Baret 1990 (PROSPECT). Oke 1987 (albedo table). Stephenson 1998 (water balance). Belnap et al. 2001 (biocrusts). Crowther et al. 2015 (tree count).
- Historical accounts in research 03 (Russell 1840 to 1841, Fremont 1843, Clayton 1847), GLO survey notes, early photographs: qualitative checks of pre-settlement structure (grass vs sagebrush on the valley floor).
- Reference photos of relatively intact bench steppe, canyon forest and alpine turf with known position and time (`bench/references/`).

## Open questions

1. **Who places plants: ecology (this spec) or each plant layer?** procgen-core's band table and world-state's examples assume each plant layer places its own instances (`layer: "trees-conifer"`). This spec proposes ecology places by lifeform class because: the cover and composition contracts are ecology's and cannot be guaranteed if four layers place independently; cross-lifeform exclusion would be duplicated; mixed aspen-conifer stands cross the `trees-conifer` / `trees-broadleaf` boundary, and a species change would otherwise move a plant between key spaces. Cost: `ObjectKey.layer` becomes a placement class id, and world-state examples change. Cross-cutting, so ADR (`ecology-0002`) before the plant layer specs are written. **Resolved by [ADR 0012](../../docs/decisions/0012-plant-placement-ownership.md), accepted 2026-12-11** (ecology places discrete plants; classes by growth form, not current height; adds `ecology.clone`; integer `t24` per placement cell instead of Q16 densities). This spec follows it (Community state and placement, rules 4 and 5; Outputs).
2. **Date of The Dive.** Phenology changes the valley's orbital colour from green (May) to tan (August) to snow (January). Default for validation: July to August snow-free.
3. **Present-analog bias.** How far are today's least-modified pixels from 1800 to 1840 vegetation? Repeat photography and GLO notes could bound it; until then the reflectance target cannot be tighter than that bias.
4. **Fire regime.** Keep LANDFIRE's reference proportions (including Indigenous burning, ADR 0004) or lengthen toward lightning only (research 03 question 6)? Changes how much aspen, oak and open grassland appear.
5. **Owner of the far-field land material.** This spec puts it in ecology because the aggregate is vegetation-weighted; `materials` could own the kernel evaluation with ecology supplying coefficients. Either is fine; one owner must be named before M2.
6. **RGB vs spectral.** Comparing render RGB with satellite bands carries a band-mapping error, and NDVI needs NIR. ARCHITECTURE question 8 (spectral vs RGB) decides whether bakes stay RGB plus an NIR validation channel.
7. **Climate licence for `open`.** PRISM's terms are not verified; Daymet's licence is unverified; CHELSA is CC0 but its climatologies are 1981 to 2010, not the epoch.
8. **SSURGO under cities.** Is nearest-natural-unit fill good enough, or do pre-urban soil surveys (1970s Salt Lake Area survey, UNVERIFIED availability) exist in digital form?
9. **Hotspot.** RossThick-LiSparse underestimates the hotspot; a hotspot-modified kernel (Jiao et al. 2016) may be needed when the sun is behind the camera on the Dive.
10. **Do sub-30 m community edges follow terrain?** In the 90 m to 30 m transfer test no terrain feature beat smoothing (`ecology-0005`). Hypothesis (unverified): BpS Remap boundaries come largely from EVT-based classification, not terrain rules, so 30 m BpS cannot teach terrain-following. Test: score level-21 forest edges against the Meta/WRI 1 m canopy height model (CC BY 4.0, evaluation only) on least-modified slopes; if terrain features predict CHM forest edges, fit tau on that instead.

## Stands: where stems stand and how big they are

`src/stand` (GPU twin `shaders/stand.slang`) turns a cover and a usual tree height per level-21 cell into stems, as an integer function of the cell address. Nothing is simulated or stored, two windows always agree, and the count of any cell from level 17 to 22 is the exact sum of its children.

**What was wrong.** Each cell drew its own tree and its own size. Tree tops from the 1 m lidar canopy raster of Mount Olympus (UTM tile 435_4501, 1.1 km2, tops of 5 m and more), the same search on a raster drawn from each rule, both given the lidar's cover per 35 m block:

| Statistic | Lidar | Before (`map.rs` at 1cb062b3) | `stand` |
|---|---|---|---|
| Height correlation of pairs 7 to 10 m apart (0: unrelated) | 0.47 | 0.02 | 0.53 |
| Same, 25 to 40 m apart | 0.28 | 0.01 | 0.38 |
| Small trees (under 8 m) 7 to 10 m from tall ones (14 m), against chance | 0.45 | 1.10 | 0.34 |
| Pairs of tall trees 7 to 10 m apart, against chance | 1.82 | 1.29 | 1.69 |
| Pairs of small trees 5 to 7 m apart, against chance | 2.87 | 1.48 | 2.69 |
| Cover over 3 m | 0.470 | 0.369 | 0.481 |
| Tree tops found | 13,814 | 20,574 | 22,387 |

Utah inventory plots (FIA, since 2000), counts in the four 7.3 m subplots, variance over mean: spruce-fir 2.5 (398 plots), aspen 3.3 (360), pinyon-juniper 1.4, woodland hardwoods 4.9. The old rule gives 1.1 on this tile; `CONIFER` gives 2.5 and `ASPEN` 3.3. A map with room for one tree per 4.4 m cell reached only 1.0 to 1.3 with the new rule (`tallest`), because a subplot is only 8.7 cells.

**Landform matters less inside a block than we assumed.** With the cover of the 36 m block known, hollows at 8, 30 and 100 m, ledges, aspect and slope together explain 1.6% of where trees of 5 m stand (8% in sparse cover; slopes under 48 degrees, `tools/stand_lidar.py terrain`). They matter for how much cover a block has, which the data already says. `Site::prefer_q8` takes them, but keep them within about half a doubling (128). Cracks thinner than a metre are not in this lidar.

**How.** (1) Cohort patches of about 280, 70, 35 and 18 m (nearest jittered centre through a warp) each carry a hashed size and stocking: trees that started together after a fire, slide or beetle outbreak. Small patches hold more stems. (2) A 71 m root cell takes its count from the cover alone, then five splits of 4 share it by weight with systematic rounding, so the parts add up. (3) A stem leaves a neighbour's crown inside its own cell, and one under a taller crown stays shorter.

**Not matched yet.** The search finds 1.6 times the lidar's tops (stems over 6.5 m are 357 per ha against 402 in the median spruce-fir plot, so the lidar search is probably losing trees in rough crowns: not proven). The tallest 1% are 33 m, not 29. Pairs under 4 m apart are too rare. Below 2,300 m (tile 433_4501, oak and maple) small trees keep away from tall ones, and the lidar shows they do not. The constants were tuned on these same four tiles, so this is a fit, not a held-out test. Avalanche paths and fire edges are not traced down the slope; they come only as patches.

Run `cargo test -p stw-ecology --test stand -- --nocapture` (statistics before and after, exact counts) and `tools/stand_lidar.py` with `examples/stand_lidar.rs` (four lidar tiles, maps). One 11 km map (2560 x 2560 site cells, all forested) takes about 18 s on one desktop thread; windows can be split over threads freely.

Sources: Reineke 1933 (J. Agric. Res. 46: self-thinning); Lister and Leites 2018 (hierarchical placement, large trees first, [USFS 57211](https://research.fs.usda.gov/treesearch/57211)); Popescu and Wynne 2004 (tree tops by a height-dependent window); [FIA DataMart](https://research.fs.usda.gov/products/dataandtools/fia-datamart); USGS 3DEP Wasatch 2013 lidar.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-ecology). Decisions proposed: one community state per point drives everything downward; fractions in area-weighted pyramids; Boolean cover-density inversion with a measured correction; realized-instance aggregates below `L_real` (N >= 4,500 instances per cell) so the far field matches the actual plants; far-field appearance as linear RossThick-LiSparse kernels baked from the near-field generators, never fitted to satellite data; validation as black-sky nadir BRF against MCD43A4 NBAR and Landsat C2 L2 on natural analog pixels with a stated present-analog bias; ecology places plants by lifeform class with integer-only decisions (needs ADR, `ecology-0002`). Follow-up tasks `ecology-0002` to `0008`.
- 2026-12-11: brought in line with accepted ADR 0012 and ADR 0010 Amendment 1 (claude-agent-docs, docs only): placement classes by growth form plus `ecology.clone`, placement order clone, tree, shrub, clump; survival by `survives_q` with a published `t24` instead of `survives_q32` and Q16 densities; B2 forest as the stand material with a tree-by-tree handoff at about 1 km; the 1 px crown size uses a stand-grown 4 m crown (Bechtold 2004), matching `trees-conifer`, instead of S5's open-grown 6.6 m.
- 2026-12-11: `ecology-0003` community tables from data (claude-agent-eco1). `data/`: communities.csv (57 BpS models: AOI area, elevation p5/p50/p95 all and by N/E/S/W/flat, fire regime, top ecosites, composition sources), succession.csv (203 classes: reference %, upper lifeform, cover and height ranges, stand-age range, indicator species), composition.csv (4,210 rows, 343 native taxa; sources ESD production via SSURGO `coeplants`, FIA basal area / density / understory cover, AIM cover, BpS dominants; stratum per row; full table under `$STW_DATA/derived/ecology/`), ecosites.csv, plot_baselines.csv (Bray-Curtis and KS plot-to-plot baselines for 15 communities, public and held-out), species.csv (nativity per symbol with reasons), manifest.json. Plot reference sets under `$STW_DATA/refs/ecology/` (manifest `bench/refs/public/ecology/plots.manifest.json`). `ecology/community_table_coverage` 100.0%, `ecology/introduced_species_count` 0. NLCD developed or cultivated: 862.6 km^2, 99.41% has a vegetated BpS. SSURGO components without an ecosite: 828.5 km^2, of which 164.7 km^2 human-made. Attempts in `experiments.jsonl`.
- 2026-12-11: `ecology-0005` community field crate (claude-agent-eco2). New crate `stw-ecology` (workspace member): `community_at`, `stratum_cover`, page reader, GPU buffers and the Slang twin; builder `tools/build_field.py` and figure `tools/field_figures.py`. Full AOI: 170.9 M level-21 leaves (10.3 M on lidar), 58 communities including water. `ecology/bps_agreement_30m` 99.74% held out (prior only 99.15%); 2.9% of leaf area changes community, 29% of leaves carry a second community above 10%. Terrain conditioning: no measurable skill at 30 to 90 m (best terrain config ties smoothing within 0.02 pp); kept a weak term, Open question 10. Tests: pyramid cover rule, coarse state rule, builder samples reproduced, CPU vs GPU 0 mismatches on 10^6 points at levels 18 to 24 (L40S; synthetic and built field); pyramid exact over all 57.0 M AOI cover cells. Gallery `2026-12-11/850`. Attempts in `experiments.jsonl`.
- 2026-12-11: `ecology-0009` woody BpS under the city (claude-agent-ecology4). Evidence that LANDFIRE BpS reads present woody cover: Gambel oak 1098 below 1,400 m sits 80% on developed land; flagged oak lies 0.7% on MLRA 047 mountain ecosites (natural oak 65.8%), the rest on 028A valley sites (Wet Saline Meadow, Lakeshore Marsh, Alkali Flat) or urban land; it forms block-shaped patches with straight edges in the city (gallery 991). Envelope test and refill as in Un-humaning rule 2; 50.6 km^2 relabelled (oak to Montane Sagebrush Steppe 21.0, oak to Greasewood Flat 10.7, patchy oak to mountain big sagebrush steppe 5.7, oak to Montane Riparian 2.2 km^2, ...). Refill skill on hidden natural 1 km discs 57.6% (spatial-only 52.2%). Valley floor 1,285 to 1,400 m upland woody share 3.57% to 0.25%; Valley View 2 km disc 2.43% to 0; standpoint pixel oak to Montane Sagebrush Steppe; live trees within 3 km 43,619 to 1,662 (gallery 990 to 994). Field v2 `bps_agreement_30m` 99.735% (v1 99.739%). Rejected first: a two-sided all-feature envelope (flags 176 km^2 of valley sagebrush through truncation, passes oak through wetland contamination). Riparian check for the lead: Mill Creek's 13.5% tree cover is the class landscape mean (closed class C 27% x the 50% midpoint of a 0 to 100 mapping rule), not dilution (the strip is 60 to 120 m wide); task `ecology-0010`.

- 2026-12-14, valley-view-0032. [Forward sector census](../../docs/research/natural-valley.md) found steppe at the viewer and the first riparian crossing at about 730 m on heading 156. Verify channel location before changing canopy cover. Maturity remains M1.
- 2026-12-24: autumn (claude-agent-autumn, proposed [ADR 0130](../../docs/decisions/0130-autumn-phenology.md)). `shaders/autumn.slang` and `src/phenology.rs`: turn day, colour and leaf fall of six plant groups by elevation, slope and individual, fitted to 466 HLS scenes of 2019 to 2024 (rms 3 to 9% of the summer reflectance, aspen 17%). Pass `season.surface` (0.13 to 0.25 ms at 1600x900 on an RTX 4090, GPU shared) publishes `season.canopy` and `season.ground` for days 234 to 335. Found on the way: central Wasatch aspen turns on nearly the same day from 2,250 to 3,000 m; maple and oak turn 8 to 9 days earlier per km up. A ratio to the community's mean summer colour fails wherever a layer's own green is stronger than that mean; blend to the absolute colour instead. Render with `bench/autumn.sh`.
- 2026-12-24 alpine ground (alpine lane, [ADR 0107](../../docs/decisions/0107-alpine-ground.md), Proposed). `alpine.rs` and `shaders/alpine.slang`: slab, talus, turf and lasting snow above 2,760 m, and on scoured basin floors down to 2,560 m under high ground (view-lake). The 30 m July albedo gives plant cover (red reflectance 0.18 bare to 0.06 covered) and crown cover (dark, neither green nor blue); lidar roughness at 4 m tells bedrock from scree. `Field::mix` is the CPU twin for roots. Scorecard: `bench/alpine/run.sh NAME VIEW[,VIEW...]`, nine Cecret Lake photos. What did not work: darkness alone for trees (lakes and lush meadow are as dark), green over red for turf (forest and meadow edges both blur into it), relief alone for bedrock (correlation with satellite bareness 0.0; slope 0.25).
- 2026-12-24, valley-floor. `src/landcover.rs`: level-18 community states and the river network as four shares per 35 m cell (shrub cover, moisture, salt, steppe share) for the steppe in `materials` (ADR 0103). The shares per community are estimates from the BpS descriptions, not plot cover: replace them when ecology-0007 has succession classes. Maturity unchanged.
- 2026-12-25, doc-ecology. Outputs now name what other layers already use: clones, leaf season, land cover, state words. No code changed. Two uses are wrong rather than undocumented and became tasks: ecology-0011 (page files opened by `materials` and `grass`) and materials-0011 (steppe wetted along the raw river bake).
- 2026-12-25: `alpine::Field::shared` holds one slot per anchor: a finished field can be read while another is baked.
