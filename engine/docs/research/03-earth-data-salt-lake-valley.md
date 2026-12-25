# 03: Earth Data for a Natural, Human-Free Salt Lake Valley (and the Planet)

Status: research, Phase 0. Researched 2026-12-10. Feeds layers `data-pipeline`, `planet-shape`, `terrain`, `geology`, `soil`, `water-lakes`, `water-rivers`, `ecology`, `atmosphere`, `celestial`, `fauna-*`, `time-slider`.

Conventions: "UNVERIFIED" marks claims I could not confirm from a primary source during this pass. Sizes marked "estimate" are my own arithmetic, not published figures. Licenses must be re-checked at download time and recorded in the source manifest (see Pipeline).

## TL;DR

- **Elevation stack:** GEBCO 2026 (15 arc-second, public domain) for oceans; Copernicus GLO-30 (free worldwide license, but it is a surface model that includes trees and buildings) plus a bare-earth 30 m model for land; USGS 3DEP 1 m and UGRC 0.5 m lidar DTMs for the Salt Lake Valley and Wasatch Front. For bare earth globally prefer **GEDTM30 (CC BY 4.0)** over **FABDEM (CC BY-NC-SA 4.0, non-commercial)** unless the project is certain to stay non-commercial.
- **Natural vegetation:** LANDFIRE Biophysical Settings (BpS, 30 m, pre-Euro-American vegetation) as the regional backbone, refined by NRCS SSURGO soils linked to Ecological Site Descriptions (ESD) "reference state" plant communities. This soil-to-ecosite link is the single most useful trick for un-humaning vegetation at 1:24k detail.
- **Un-humaning terrain is a real work item, not a cleanup pass.** Lidar bare-earth DEMs remove buildings but keep freeways, gravel pits, tailings, dikes, causeways, evaporation ponds, and the Bingham Canyon pit (about 4 km wide, about 1.2 km deep). Small features: mask and inpaint. Large features: reconstruct from historical USGS topographic maps plus geomorphic infill.
- **Water:** set Great Salt Lake to its estimated natural mean of about **4,200 to 4,207 ft (1,280 to 1,282 m)** instead of today's ~4,190 ft, remove the railroad causeway (no north/south salinity split), dikes, and evaporation ponds. Use the USGS half-meter topobathymetric model of the lakebed to flood to any level.
- **Baseline epoch recommendation:** call it the **Natural Present** (proposed id `NP-1991-2020`): present-day geology and lidar-epoch terrain with human landforms reverted, 1991-2020 climate normals, vegetation and fauna as reference communities of roughly 1800 to 1840 CE (pre-settlement), excluding introduced species. It is not a counterfactual "humans never evolved" Earth (see section 8).
- **Planetary frame:** store sources in their native CRS; build engine tiles on a WGS84 ellipsoid cube-sphere quadtree with ellipsoidal heights, converting NAD83(2011)/NAVD88 lidar through PROJ grids. A 512-sample tile at cube level 15 is about 0.6 m.

## 1. Dataset table

### 1a. Global elevation and bathymetry

| Name | What | Resolution | License | URL |
|---|---|---|---|---|
| Copernicus DEM GLO-30 / GLO-90 | Global DSM from TanDEM-X (2011-2015), includes canopy and buildings; EGM2008 heights | 1 arc-sec (~30 m) / 3 arc-sec | Free worldwide license; Armenia/Azerbaijan opened in the Dec 2023 release (some catalogs still show the old exception). Attribution required | https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM ; license PDF https://documentation.dataspace.copernicus.eu/APIs/SentinelHub/Data/DEM/resources/license/License-COPDEM-30.pdf ; AWS mirror https://aws.amazon.com/marketplace/pp/prodview-yl3hc4awgb5pu |
| FABDEM V1-2 (Jan 2023) | Copernicus GLO-30 with forests and buildings removed by ML; 60S to 80N | 1 arc-sec | **CC BY-NC-SA 4.0** (non-commercial, share-alike). Commercial license sold by Fathom | https://data.bris.ac.uk/ (record s5hqmjcdj8yo2ibzi9b4ew3sn) ; https://www.fathom.global/insight/fabdem-download/ |
| GEDTM30 v1.2 (Mar 2026) | Global ensemble bare-earth DTM plus multiscale terrain variables (OpenLandMap); no Antarctica | 30 m | CC BY 4.0 per repo and paper; some Zenodo records say "testing purposes only", check release | https://codeberg.org/openlandmap/GEDTM30 ; https://peerj.com/articles/19673 ; https://zenodo.org/records/18887460 |
| NASADEM | Reprocessed SRTM (2000), 60N to 56S | 1 arc-sec | Public domain (NASA) UNVERIFIED, treated as such by most catalogs | https://www.earthdata.nasa.gov/ (search NASADEM_HGT) |
| ALOS AW3D30 v4.1 | JAXA optical DSM, global except Japan and Antarctica | 1 arc-sec | Free for commercial and non-commercial use under JAXA Terms of Use (attribution) | https://www.eorc.jaxa.jp/ALOS/en/dataset/aw3d30/aw3d30_e.htm |
| GEBCO_2026 Grid | Continuous land plus ocean terrain; ice-surface and sub-ice versions; TID grid gives source type per cell | 15 arc-sec (43,200 x 86,400) | "Placed in the public domain and may be used free of charge"; citation requested | https://www.gebco.net/data-products/gridded-bathymetry-data |

Sizes: GEBCO 2026 is ~4 GB zipped / ~7 GB uncompressed per variant (netCDF or GeoTIFF); TID grid ~92 MB zipped. Copernicus GLO-30 global is roughly 0.5 to 1 TB as compressed GeoTIFF tiles (estimate, UNVERIFIED). One 1x1 degree GLO-30 tile is 3600 x 3600 float32 = ~52 MB uncompressed.

### 1b. High-resolution Utah

| Name | What | Resolution | License | URL |
|---|---|---|---|---|
| UGRC 2013-2014 Wasatch Front & Wasatch Fault lidar | ~1,422 sq mi, urban Salt Lake and Utah counties plus the Wasatch Fault zone; QL1, 8 pts/m2 | 0.5 m bare-earth hydro-flattened DTM (.img), 9.25 cm vertical RMSE | Not stated on page; Utah state data generally open UNVERIFIED | https://gis.utah.gov/products/sgid/elevation/lidar/ ; download https://raster.utah.gov |
| UGRC 2023 Salt Lake County lidar | ~493 sq mi valley floor, QL1, 8 pts/m2, collected Oct-Nov 2023 | 0.5 m bare-earth DEM and DSM (.tif), 10.0 cm RMSE | Not stated | same as above |
| UGRC 2006 Wasatch Front lidar | ~1,283 sq mi, older | 1 to 2 m DEMs | Not stated | same |
| UGRC 2011 and 2016 Great Salt Lake (and Utah Lake) shoreline lidar | Lake margins | varies | Not stated | same |
| UGRC statewide lidar baseline (completed late 2024) | "Vast majority" of Utah; 1 m mosaicked tiles announced | 1 m | Not stated | https://gis.utah.gov/blog/2024-12-13-statewide-lidar-products-now-available/ |
| USGS 3DEP DEMs | Seamless 1/3 arc-sec (~10 m) nationwide; 1 m project DEMs where QL2+ lidar exists | 10 m, 1 m | Public domain (US federal) | https://www.usgs.gov/3d-elevation-program ; https://apps.nationalmap.gov/downloader/ |
| USGS 3DEP point clouds (EPT/COPC on AWS) | Classified LAS points, bulk cloud access | point cloud | Public domain | https://registry.opendata.aws/usgs-lidar/ |
| USGS Great Salt Lake half-meter topobathymetric model and elevation-area-volume tables (2002-2016) | Lakebed plus shore; lets us flood the lake to any level | 0.5 m | Public domain | https://www.usgs.gov/centers/ut-water/science/great-salt-lake-elevations |

Projection note: most UGRC lidar is UTM NAD83(2011) zone 12N, meters, NAVD88, with the geoid model varying by project (check each report). Tiles follow US National Grid naming. Coverage of the Oquirrh crest and the upper Wasatch is not named on the UGRC page; the statewide baseline should cover them but this is UNVERIFIED until checked in the Utah Lidar Coverage app.

Size estimate: a 1 x 1 degree box around the valley (~85 x 111 km) at 1 m is ~9.4 billion samples, ~38 GB as float32 uncompressed; the 493 sq mi 2023 county collection at 0.5 m is ~5.1 billion samples, ~20 GB uncompressed. Download only an AOI window via HTTP range reads.

### 1c. Vegetation, soils, geology, hydrology (US)

| Name | What | Resolution | License | URL |
|---|---|---|---|---|
| LANDFIRE BpS (LF 2020; no new data vs LF 2016 Remap) | Vegetation likely present before Euro-American settlement, based on biophysical environment and historical disturbance; NatureServe Ecological System names | 30 m | US federal (USGS/USFS), public domain UNVERIFIED (no explicit statement found) | https://landfire.gov/bps.php ; https://landfire.gov/version_download.php (CONUS BpS ~1.95 GB) |
| LANDFIRE BpS models and descriptions | State-and-transition models, fire return intervals, succession classes per BpS | per class | same | https://landfire.gov/bps-models.php |
| LANDFIRE EVT / ESP | Existing vegetation type (validation, and to see what humans changed); Environmental Site Potential | 30 m | same | https://landfire.gov |
| NRCS SSURGO / gSSURGO / gNATSGO | Soil map units, components, horizons, texture, depth, color, ecological site IDs | 1:12k to 1:24k polygons; gSSURGO 10 m raster | Public domain | https://www.nrcs.usda.gov/resources/data-and-reports/soil-survey-geographic-database-ssurgo ; Soil Data Access API https://sdmdataaccess.nrcs.usda.gov |
| NRCS Ecological Site Descriptions (EDIT) | Reference (historic climax) plant community per ecosite, with species and cover; MLRA 028A (Great Salt Lake Area) and 047 (Wasatch and Uinta Mountains) | per ecosite | Public domain | https://edit.jornada.nmsu.edu/catalogs/esd/028A/ (example R028AY025UT Wet Saline Meadow) |
| UGS / USGS geologic maps | Salt Lake City 30x60 quad, 1:24k quads, Quaternary/Lake Bonneville maps, Quaternary fault database | 1:24k to 1:500k | Public (state/federal) | https://geology.utah.gov/map-pub/ ; USGS SGMC https://mrdata.usgs.gov/geology/state/ |
| USGS NHD / NHDPlus HR (static) and 3DHP | Streams, lakes, springs. NHD retired 2023-10-01; 3DHP now in production, lidar-derived where available, NHD used as bridge | 1:24k and better | Public domain | https://www.usgs.gov/3dhp ; https://www.usgs.gov/national-hydrography/nhdplus-high-resolution |
| BLM GLO survey plats and notes (1850s-1870s Utah) | Earliest systematic maps of streams, marshes, timber, "bunch grass" notes on section lines | township plats | Public records | https://glorecords.blm.gov |
| USGS Historical Topographic Map Collection | Early 1900s to modern topo maps; source for pre-mine and pre-freeway surfaces | 1:24k to 1:250k | Public domain | https://www.usgs.gov/programs/national-geospatial-program/historical-topographic-maps-preserving-past |
| USGS USMIN mine features | Mapped pits, tailings, dumps | vector | Public domain | https://mrdata.usgs.gov/usmin/ |
| NLCD / Annual NLCD | Developed and impervious classes for the human-feature mask | 30 m | Public domain | https://www.mrlc.gov |

### 1d. Climate, snow, sky

| Name | What | Resolution | License | URL |
|---|---|---|---|---|
| PRISM 1991-2020 normals | Monthly precip, Tmin/Tmax/Tmean, dewpoint, VPD | 800 m (free), 4 km | Free normals with attribution; ordered high-res time series are paid and commercial use restricted. Read terms page | https://prism.oregonstate.edu/normals ; https://prism.oregonstate.edu/terms |
| Daymet V4 | Daily weather 1980 to present, North America | 1 km | Free with citation (NASA ORNL DAAC) | https://daymet.ornl.gov |
| ERA5 / ERA5-Land | Hourly reanalysis 1940 to present (wind, humidity, radiation, snow) | 0.25 deg / 0.1 deg | Copernicus licence (reported moved to CC BY 4.0 in 2025, UNVERIFIED) | https://cds.climate.copernicus.eu |
| SNODAS | Daily snow depth and SWE, CONUS | 1 km | Public domain (NOAA) | https://nsidc.org/data/g02158 |
| NRCS SNOTEL stations | Point snowpack in the Cottonwood canyons, Parleys etc. | stations | Public domain | https://www.nrcs.usda.gov/resources/data-and-reports/snow-and-climate-monitoring-predefined-reports-and-maps |
| MERRA-2 aerosols | AOD by species (dust, sea salt, sulfate, BC, OC) | 0.5 x 0.625 deg | NASA, free | https://gmao.gsfc.nasa.gov/reanalysis/MERRA-2/ |
| CAMS EAC4 reanalysis | Aerosol species, ozone | 0.75 deg | Copernicus licence | https://ads.atmosphere.copernicus.eu |
| AERONET | Ground sun-photometer AOD, Angstrom exponent, single scattering albedo; nearest Utah site UNVERIFIED | stations | Free with citation | https://aeronet.gsfc.nasa.gov |
| Sun position | NREL Solar Position Algorithm; JPL DE440 ephemerides for sun and moon; TSIS-1 HSRS solar spectrum | analytic | Public | https://midcdmz.nrel.gov/spa/ ; https://ssd.jpl.nasa.gov/planets/eph_export.html |

### 1e. Global equivalents (so the approach scales)

| Name | What | Resolution | License | URL |
|---|---|---|---|---|
| Hengl et al. 2018 Potential Natural Vegetation | Global PNV biomes (BIOME 6000 trained random forest), monthly FAPAR | 1 km | CC BY 4.0 | https://peerj.com/articles/5457 ; data https://doi.org/10.7910/DVN/QQHCIK |
| RESOLVE Ecoregions 2017 | 846 terrestrial ecoregions, 14 biomes | vector | CC BY 4.0 UNVERIFIED | https://ecoregions.appspot.com |
| SoilGrids 2.0 | Global soil properties with uncertainty, 6 depths | 250 m | CC BY 4.0 (2016 version was ODbL) | https://soilgrids.org |
| CHELSA v2.1 climatologies | Monthly climate, bioclim, downscaled with terrain | 30 arc-sec (~1 km) | CC0 1.0 (projections may be CC BY 4.0) | https://www.chelsa-climate.org/datasets/chelsa_climatologies |
| WorldClim 2.1 | 1970-2000 monthly climate, 19 bioclim | 30 arc-sec to 10 arc-min | Site says "provided for use in research and related activities"; commonly understood as non-commercial without permission UNVERIFIED. Prefer CHELSA | https://www.worldclim.org/data/worldclim21.html |
| TerraClimate | Monthly water balance 1958 to present | ~4 km | Public domain/CC0 UNVERIFIED | https://www.climatologylab.org/terraclimate.html |
| ESA WorldCover 2020/2021 | Present land cover (reference and human mask) | 10 m | CC BY 4.0 | https://esa-worldcover.org |
| Global canopy height (Lang et al. 2023; Meta/WRI 1 m) | Tree height for bare-earth correction and forest structure validation | 10 m / 1 m | CC BY 4.0 | https://langnico.github.io/globalcanopyheight/ ; https://registry.opendata.aws/dataforgood-fb-forests/ |
| HydroSHEDS / HydroRIVERS / HydroLAKES | Global rivers, basins, lakes | 15 arc-sec derived | Free with attribution (check version license) | https://www.hydrosheds.org |
| MERIT Hydro | Hydrologically adjusted elevation and flow directions | 3 arc-sec | Dual CC BY-NC 4.0 or ODbL 1.0 UNVERIFIED | https://hydro.iis.u-tokyo.ac.jp/~yamadai/MERIT_Hydro/ |
| JRC Global Surface Water | Water occurrence 1984 to present | 30 m | Free with attribution | https://global-surface-water.appspot.com |
| Randolph Glacier Inventory 7.0 | Glacier outlines | vector | CC BY 4.0 | https://www.glims.org/rgi_user_guide/ |
| GLiM / Macrostrat | Global lithology; stratigraphy and geologic map API | 1:3.75M / multi | GLiM CC BY UNVERIFIED; Macrostrat CC BY 4.0 | https://macrostrat.org |
| Sentinel-2 L2A, Landsat C2, HLS, NAIP | **Reference and validation only, never textures** (spectral targets for materials, phenology curves, A/B bench) | 10 m, 30 m, 30 m, 0.6 m (US) | Sentinel: free, "contains modified Copernicus Sentinel data"; Landsat, HLS, NAIP: public domain | https://dataspace.copernicus.eu ; https://www.usgs.gov/landsat-missions ; https://www.fsa.usda.gov/ (NAIP) |

## 2. Salt Lake Valley natural baseline by elevation zone

Elevations are approximate and shift with aspect (north slopes run cooler and wetter, so zones drop several hundred feet on them), soil, and cold-air pooling. Anchors: Great Salt Lake natural mean ~4,200 ft (1,280 m); Jordan River ~4,220 to 4,500 ft; Provo shoreline ~4,740 to 4,840 ft (1,445 to 1,475 m; varies by isostatic rebound); Bonneville shoreline ~5,100 to 5,300 ft, ~5,200 ft on the Salt Lake City east bench; Broads Fork Twin Peaks ~11,330 ft (3,453 m); American Fork Twin Peaks ~11,489 ft (county high point; Wikipedia gives 11,461). Oquirrh high point not confirmed (UNVERIFIED; roughly 10,000 to 10,600 ft).

Expected LANDFIRE BpS classes below are inferred from regional knowledge and must be confirmed by sampling the BpS raster over the AOI (first task for `ecology`).

**Lake, playa, and marsh (4,190 to 4,215 ft).** Open hypersaline water with brine shrimp and brine flies; microbialite reefs on the lakebed. Mudflats and playas, bare or with pickleweed (Salicornia), iodinebush, and inland saltgrass (Distichlis spicata). Where the Jordan, Bear, and Weber deltas freshen the margin: emergent marsh of hardstem bulrush (Schoenoplectus acutus), alkali bulrush (Bolboschoenus maritimus), cattail, and native reed; fringe wetlands and wet saline meadow (ESD R028AY025UT). Pioneers recorded bulrushes up to 15 ft. No invasive Phragmites haplotype. BpS likely: Inter-Mountain Basins Playa; North American Arid West Emergent Marsh; Inter-Mountain Basins Greasewood Flat.

**Valley floor (4,215 to ~4,500 ft).** Saline lowlands west of the Jordan: greasewood, shadscale, mixed salt desert scrub, alkali sacaton, saltgrass meadows. Moister bottomlands: tall grass meadows (1847 accounts describe grass four to six feet high; basin wildrye, Leymus cinereus, is the likely species, UNVERIFIED). Better-drained flats: bunchgrass with basin big sagebrush and rabbitbrush. Pioneer accounts suggest grass dominated over sagebrush on much of the floor at settlement; sagebrush expansion followed grazing. Fire: a valley-wide fire in autumn 1840 is recorded (Russell 1841). Spring-fed wetlands and thermal springs along the Wasatch Fault (Warm Springs, Beck's Hot Springs area) are natural and should exist.

**Jordan River and canyon riparian corridors (4,220 ft up to ~10,000 ft).** The Jordan as a meandering, marshy, beaver-dammed channel with oxbows, not today's channelized river. Fremont cottonwood, box elder, coyote and other willows, water birch on the valley reaches; narrowleaf cottonwood, alder, red-osier dogwood, willow, aspen up the canyons. Early travelers (Clayton 1847) describe willows over 20 ft, rose, gooseberry, currant, hops, elderberry in the Weber gap. City Creek, Red Butte, Emigration, Parleys, Mill Creek, Big and Little Cottonwood, and Bells creeks flow west across the benches to the Jordan. BpS likely: Rocky Mountain Lower Montane-Foothill Riparian Woodland and Shrubland.

**Benches and Lake Bonneville terraces (4,500 to 5,300 ft).** Wave-cut Provo and Bonneville benches, deltas at canyon mouths, gravel spits (Point of the Mountain is a Provo-level spit). Bunchgrass steppe: bluebunch wheatgrass (Pseudoroegneria spicata), Indian ricegrass, needle-and-thread, Sandberg bluegrass, with Wyoming and basin big sagebrush, arrowleaf balsamroot, and spring wildflowers. Few trees on benches at settlement. Biological soil crust between bunches. No cheatgrass (introduced). BpS likely: Inter-Mountain Basins Big Sagebrush Steppe / Shrubland.

**Foothills and mountain brush (5,000 to ~8,000 ft).** Gambel oak and bigtooth maple thickets dominate, with chokecherry, serviceberry, curl-leaf mountain mahogany on dry ridges, mountain big sagebrush and bunchgrasses in openings, Utah and Rocky Mountain juniper locally (more in the Oquirrhs and Traverse Mountains, possibly pinyon-juniper on south and west aspects). Bigtooth maple turns the slopes red in autumn. BpS likely: Rocky Mountain Gambel Oak-Mixed Montane Shrubland; Inter-Mountain Basins Montane Sagebrush Steppe.

**Montane forest (~7,000 to 10,000 ft).** Douglas fir and white fir on north slopes and canyon walls, aspen (often seral after fire, on moister sites and as large clones), Rocky Mountain juniper low, limber pine on exposed ridges. Glacial U-shaped Little Cottonwood Canyon versus fluvial Big Cottonwood; moraines at Bells and Little Cottonwood canyon mouths. BpS likely: Rocky Mountain Aspen Forest and Woodland; Southern Rocky Mountain Dry-Mesic Montane Mixed Conifer.

**Subalpine (~9,000 to 10,500 ft).** Engelmann spruce and subalpine fir, krummholz near treeline, wet meadows with tall forbs, avalanche paths of aspen, willow, and forbs. Very deep snowpack (Alta area receives on the order of 500 inches of snowfall per year, UNVERIFIED exact normal). Stand-replacing fire at long intervals. BpS likely: Rocky Mountain Subalpine Dry-Mesic and Mesic-Wet Spruce-Fir.

**Alpine (above ~10,500 ft; Twin Peaks summits).** Limited area in the Wasatch: alpine turf of sedges, alpine grasses and cushion plants, fellfields, talus of Little Cottonwood stock quartz monzonite and Precambrian quartzite, snowfields into summer. This is the Dive landing zone: the "alpine grass" blade should come from this community list (candidate genera: Carex, Poa, Festuca, Trisetum; species list to be pulled from ESD/BpS and Intermountain Flora, UNVERIFIED). BpS likely: Rocky Mountain Alpine Turf; Rocky Mountain Alpine Fell-Field.

### Fauna (for later layers)

Present before settlement with good documentary support: bison on the valley and lake shores (largely gone by the 1830s to 1840s; Walker expedition 1833 and severe winters are both cited), pronghorn ("thousands" migrating, Russell 1840), mule deer, elk (wintering herds), grizzly bear, black bear, beaver (563 pelts from Ogden Valley alone in 1825), bighorn sheep, gray wolf, coyote, cougar, bobcat, river otter, mink, muskrat, badger, jackrabbits, pika and marmot in the alpine, greater sage-grouse and Columbian sharp-tailed grouse, dusky grouse. Birds: "millions of water fowl" (Fremont 1843), American white pelican, California gull, eared grebe, Wilson's phalarope, avocet, stilt, snowy plover, sandhill crane, geese, ducks, bald and golden eagle. Fish: Bonneville cutthroat trout, Utah sucker, Utah chub, mottled sculpin (June sucker in Utah Lake). Lake: brine shrimp (Artemia franciscana), brine flies, halophilic microbes. Insects: Mormon cricket, grasshoppers, native bees; the Rocky Mountain locust (extinct ~1902, plausibly because settlers plowed its breeding valleys) is a defensible inclusion in a human-free world. Moose are a 20th-century arrival in Utah (UNVERIFIED date) and should be excluded.

Exclusion list (introduced species): cheatgrass, invasive Phragmites, Russian olive, tamarisk, Russian thistle, halogeton, smooth brome, Kentucky bluegrass (contested native status), common dandelion, common carp, European starling, house sparrow, ring-necked pheasant, chukar, honey bee.

## 3. Soils, geology, hydrology notes

- **Geology:** Wasatch Fault normal fault with triangular facets and fresh scarps (Quaternary fault database); Little Cottonwood stock (Oligocene quartz monzonite); Big Cottonwood Formation (Precambrian quartzite and shale); Paleozoic carbonates and the Pennsylvanian Oquirrh Group in the Oquirrhs; valley fill of Lake Bonneville silt, clay, sand, shoreline gravel, and deltas. Geology drives rock color, talus, and soil parent material.
- **Soils:** SSURGO map units carry ecosite IDs, so soil, natural plant community, and surface texture come from one join. Salt-affected soils near the lake; gravelly loams on benches; deep loams on fans; thin rocky soils on ridges.
- **Lake Bonneville shorelines:** Stansbury (~1,380 m, ~25 to 23 ka), Bonneville (highstand ~18.5 to 18 ka cal), Provo (after the Bonneville Flood, ~18 to 15 ka cal), Gilbert (~11.5 ka, ~50 ft above the modern lake). Shorelines are tilted by isostatic rebound (higher in the basin center). Note: older sources quote radiocarbon years (e.g. flood "15,000 years ago"; UGS PI-39 gives Provo 16,800 to 16,200 BP), which are younger than calibrated ages. Use calibrated ages in code.
- **Great Salt Lake:** USGS cites ~4,200 ft as the historical average; a modeling study estimates the natural mean without consumptive use at ~4,207 ft and that the lake is ~11 ft lower today (UDWR repeats the 11 ft figure; older studies said ~5 ft). Recorded range: ~4,211.6 ft (1986-87 high) to ~4,188.5 ft (2022 low); reading 4,190.6 ft on 2026-08-01. Recommend a default natural level of 4,204 ft (UNVERIFIED midpoint choice) with seasonal (about 1 to 2 ft) and multi-decadal variation driven by the climate layer. Natural lake: no 1959 railroad causeway (so no pink north arm versus green south arm split), no Farmington Bay or Bear River Bay dikes, no mineral evaporation ponds.
- **Hydrology:** NHDPlus HR static release is the bridge dataset; 3DHP lidar-derived lines where available. Natural flows need restoring: no diversions, canals, or reservoirs (Little Dell, Mountain Dell), Utah Lake outlet unregulated, so the Jordan's flow regime follows snowmelt.

## 4. Un-humaning strategy

### What is human-made in the terrain

| Feature | Scale | Notes |
|---|---|---|
| Bingham Canyon pit (Oquirrhs) | ~4 km wide, ~1.2 km (3,900 ft) deep, 1,900 to 2,200 acres | Removed a mountain and filled canyons with waste rock; ~10,000 acres outside the pit graded |
| Kennecott waste rock dumps and tailings impoundment (north end of Oquirrhs, Magna) | thousands of acres (UNVERIFIED) | Large raised flat-topped fills |
| Gravel pits | Point of the Mountain, Beck Street (North Salt Lake), Lake Point | Benches and spits quarried away |
| Freeways, rail grades, airport fill, landfills | linear embankments and cuts, 10 to 100 m wide | I-15, I-80, I-215, Bangerter, Legacy, SLC airport |
| Lake works | causeways, dikes, evaporation ponds (west and Bear River Bay) | Very large flat polygons in lidar |
| Canals, reservoirs, dams | Jordan and Salt Lake Canal etc.; Little Dell, Mountain Dell | Altered hydrology plus small landforms |
| Mountain grading | Alta/Snowbird/Brighton/Solitude runs and roads, SR-190/SR-210, historic mine dumps (Alta, Park City district) | Mostly vegetation, small terrain |

Lidar bare-earth classification removes buildings and vegetation but keeps all of the above. Hydro-flattening also flattens rivers and reservoirs artificially.

### Method

1. **Build a human-feature mask** (vector plus raster): NLCD developed and impervious, UGRC roads/rail/canals, USGS USMIN mine features, lake dikes and ponds from WorldCover and NAIP (reference only), plus an automatic detector for planar cut-and-fill (constant slope, sharp breaklines, flat tops) on the DTM. Store the mask as a versioned layer so every un-humaning edit is traceable.
2. **Small features (under ~150 m wide):** remove masked cells and inpaint from surrounding natural terrain (thin-plate or diffusion inpainting with breakline awareness), then re-cut natural drainage across former embankments (culverts imply buried channels). Validate with flow accumulation: no artificial sinks, streams continuous to the Jordan.
3. **Large excavations and fills (Bingham, gravel pits, tailings, airport):** reconstruct the pre-disturbance surface from the earliest suitable USGS Historical Topographic Map (digitize contours, convert to DEM, rubber-sheet to lidar control points outside the disturbance). Bingham pit operations began ~1906, so the target is a pre-1906 map; whether a sufficiently detailed edition exists is UNVERIFIED. Where maps are too coarse, fill with a geomorphic model: drainage-constrained landscape evolution (stream-power plus hillslope diffusion) seeded by the map surface and the surrounding ridge/valley pattern, then add procedural detail matching neighboring lidar statistics (slope distribution, roughness spectrum).
4. **Lake and rivers:** reset Great Salt Lake surface to the chosen natural level using the USGS topobathymetric model; delete causeways, dikes, ponds; restore Jordan River meanders using 1850s GLO plats and early topo maps as the spatial guide, with a meander generator for detail; un-hydro-flatten river reaches by inferring a bed below the water surface.
5. **Vegetation:** ignore present vegetation in human-touched cells entirely. Assign LANDFIRE BpS and SSURGO ecosite reference communities, then let the `ecology` layer place plants from terrain, soil, aspect, and water rules. LANDFIRE EVT shows where present vegetation diverges (cheatgrass, Phragmites) and serves as a test that we removed it.
6. **Validation set (reference only, `bench/references/`):** GLO survey notes, 1840s to 1870s journals and Hayden/Powell-era photographs, early aerial photography, modern photos of protected comparable sites (e.g. relatively intact bench steppe and canyon forests).

## 5. Pipeline outline

```
sources (COG/LAZ/netCDF/vector, remote)
  -> 1 catalog: STAC item per source (URL, version, checksum, license, attribution text, NC flag)
  -> 2 ingest: AOI-windowed range reads (GDAL /vsicurl/, PDAL for COPC), immutable raw store under $STW_DATA/raw
  -> 3 normalize: datum + vertical conversion, nodata, units, resample policy
  -> 4 fuse: multi-resolution elevation blend + bias correction; vector to raster
  -> 5 un-human: mask, inpaint, reconstruct, re-route hydrology, set lake level
  -> 6 derive: slope, aspect, curvature, flow, TWI, insolation, geology/soil/BpS IDs, climate fields
  -> 7 tile: cube-sphere quadtree, per-layer pyramids
  -> 8 package: content-addressed tile blobs + build manifest + generated ATTRIBUTION
```

**Coordinate system.**
- Reference frame: WGS84 ellipsoid (realized as ITRF2014/ITRF2020). Engine positions are ECEF in double precision with floating origin (owned by `core-coords`).
- Heights: store ellipsoidal heights in tiles; keep a global EGM2008 geoid tile layer so water, sea level, and "elevation above sea level" UI can be derived. Copernicus is EGM2008 orthometric; 3DEP/UGRC are NAVD88 with GEOID12B/GEOID18 (per project). Convert with PROJ transformation grids.
- Horizontal: NAD83(2011) differs from ITRF by roughly 1 to 1.5 m in Utah (UNVERIFIED exact value), which matters at 0.5 m resolution. Use time-dependent PROJ pipelines, never "NAD83 equals WGS84".

**Tiling scheme.** Cube-sphere quadtree on the ellipsoid (six faces, quadtree per face, with an area-equalizing face projection such as the S2 quadratic or tangent mapping). It avoids pole singularities and the 2:1 aspect of geographic TMS, and matches the `planet-shape` layer's stated "cube-sphere tiling". Candidate: adopt S2 cell IDs directly for addressing (well documented, hierarchical 64-bit IDs). Alternatives considered: Web Mercator (poles fail), geographic TMS as used by quantized-mesh (pole distortion), DGGS such as H3 or HEALPix (hexagons or curved diamonds complicate heightfield sampling). Resolution: cube face edge ~10,000 km; a 512-sample tile gives ~38 m at level 9, ~10 m at level 11, ~1.2 m at level 14, ~0.6 m at level 15 (estimates). Lidar AOI goes to level 15; global 30 m to level 9 or 10; GEBCO ocean to ~level 7.

**Tile payload (per layer).** Height: 16-bit quantized with per-tile offset and scale (or float32 at top levels), plus 1 to 2 samples of skirt or border for seamless normals. Classes (geology, soil, BpS/ecosite): uint16 palette IDs. Continuous fields (climate, soil properties): low-res float tiles. Compression: zstd per tile; GPU textures via KTX2 where useful. Distribution: single-file archive per region (PMTiles-style index) so builds are portable. An OGC 3D Tiles or quantized-mesh exporter is optional for interoperability, not the native format.

**Versioning and caching.**
- Pipeline is deterministic code; every derived artifact is keyed by hash(input checksums, code version, parameters). Rebuilds skip anything already cached.
- Raw data never edited; un-humaning edits are code plus versioned mask vectors (small enough for git as manifests if under size limits, otherwise in `$STW_DATA` with checksums in git).
- Each world build has an id (e.g. `NP-1991-2020/slv/2026.12.0`) and a manifest listing every source version, so a bench result can always be reproduced.
- Per AGENTS.md: no data in git; manifests and small goldens only. Long fetches write each finished tile to disk immediately and resume.

**Licensing and attribution.**
- Generate the credits screen and `ATTRIBUTION` file from the STAC catalog. Required strings include Copernicus DEM ("produced using Copernicus WorldDEM-30 (c) DLR e.V. 2010-2014 and (c) Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA"; confirm exact wording in the license PDF), GEBCO citation, CHELSA, SoilGrids, GEDTM30, Hengl PNV.
- Flag non-commercial and share-alike sources (FABDEM, WorldClim, possibly MERIT Hydro and HWSD). Maintain two build profiles: `open` (CC0, CC BY, public domain only) and `research` (may include NC). Default to `open`.
- OpenStreetMap (ODbL) is tempting for the road mask, but outputs derived from it may count as a Derivative Database under ODbL. Prefer UGRC and federal road data for masks.

## 6. Baseline epoch

**Timeline check.**
- ~50 ka: Marine Isotope Stage 3, a cool interstadial phase of the last glacial period; the basin held a relatively low lake, and Lake Bonneville had not yet risen.
- ~30 ka: Lake Bonneville begins its transgression.
- ~26 to 19 ka: Last Glacial Maximum; Wasatch glaciers reach the lake at Little Cottonwood and Bells canyons; Stansbury oscillation ~25 to 23 ka.
- ~18.5 to 18 ka (cal): Bonneville highstand (~5,200 ft at SLC) and catastrophic Bonneville Flood at Red Rock Pass, Idaho; lake drops ~300+ ft to the Provo level.
- ~15 to 12 ka: regression; Gilbert episode ~11.5 ka; Holocene begins 11.7 ka; Great Salt Lake is the remnant.
- ~13 ka or earlier: people present in the region (Paleoindian sites near the Great Salt Lake Desert; ages vary by site, UNVERIFIED specifics).
- 1847 CE: Euro-American settlement; rapid grazing, diversion, and later urbanization.

The README already says "present-day Earth with humans removed" and "pre-settlement plant communities". The confirmation is that this sits in the Holocene, well after Lake Bonneville. The "50,000 years ago" framing describes the ice age, not the target.

**Recommendation: "Natural Present" (`NP-1991-2020`).**
- Terrain and geology: lidar epoch (2013 to 2023), with human landforms reverted per section 4.
- Climate: 1991-2020 normals (PRISM, CHELSA, ERA5). This includes ~1 C of modern warming; a `pre-industrial` climate offset can be a later toggle. Pre-settlement 1840s sat at the end of the Little Ice Age, cooler and with more snow.
- Water: Great Salt Lake at natural mean (~4,204 ft default), unregulated rivers.
- Vegetation: reference communities (BpS plus ESD reference states), roughly 1800 to 1840 CE composition.
- Fire: lightning-driven regime. Caveat: LANDFIRE BpS fire return intervals implicitly include Indigenous burning; document whether we keep or lengthen them.
- Fauna: species present ~1800, minus introduced species, plus optional "lost to human causes" species (Rocky Mountain locust).
- Explicitly out of scope: a counterfactual where humans never existed for 13,000+ years. That world arguably still has mammoths, horses, camels, and ground sloths, since human hunting is one leading explanation for their extinction. Good material for a future `time-slider` "what if" layer, not the baseline.

## 7. Open questions

1. **Commercial intent.** Will the engine or its outputs ever be sold or used commercially? Answer decides FABDEM vs GEDTM30, WorldClim vs CHELSA, PRISM terms. Default assumption here: stay commercial-safe.
2. **Vertical convention.** Ellipsoidal heights in tiles with a geoid layer (recommended), or orthometric throughout? Needs an ADR with `core-coords` and `planet-shape`.
3. **Tiling ADR.** Adopt S2 cells as the addressing scheme or a custom cube mapping? Tile size 256 vs 512?
4. **Lake level default.** 4,200, 4,204, or 4,207 ft? Static or climate-driven from day one?
5. **Bingham reconstruction fidelity.** Is a historically grounded reconstruction required, or is a plausible procedural ridge acceptable for M2? Historical map availability before 1906 is confirmed (2026-12-25): USGS PP 38 plate 1, surveyed 1899 to 1900, 50 ft contours; see [unhumaning-mines.md](unhumaning-mines.md).
6. **Fire and Indigenous presence.** Keep LANDFIRE fire regimes (which include Indigenous burning) or adjust toward lightning-only? This changes how much aspen, oak, and open grassland appear.
7. **Status of UGRC 2023 county DEM and statewide 1 m mosaic downloads**, and exact license text for UGRC products: check raster.utah.gov.
8. **Global bare earth quality in forests and mountains:** benchmark GEDTM30 vs FABDEM vs Copernicus minus canopy height against 3DEP lidar in the Wasatch (a good first `terrain` measurement task).
9. **Atmosphere baseline:** remove anthropogenic aerosols (sulfate, black carbon) but keep dust, sea salt-like lake brine aerosol, biogenic and wildfire organics. Use CAMS/MERRA-2 species split; quantify the visual difference of a human-free sky.

## Sources consulted (beyond the table)

- Copernicus GLO-30 release history: https://sentinels.copernicus.eu/-/copernicus-dem-30-metre-dataset-now-freely-available
- FABDEM license summary: https://gee-community-catalog.org/projects/fabdem/
- UGRC lidar pages and 2024 statewide announcement (above).
- LANDFIRE BpS overview: https://landfire-tnc.github.io/LANDFIRE_101/LANDFIRE_Datasets/1_Vegetation/Biophysical_Settings/1-bps.html
- Presettlement Wasatch environment (Ogden 1825, Russell 1840-41, Fremont 1843, Clayton 1847 accounts): https://rsc.byu.edu/far-away-west/place-which-god-us-prepared-presettlement-wasatch-range-environment
- Central Wasatch vegetation zones: https://cwc.utah.gov/central-wasatch-dashboard/vegetation
- Great Salt Lake levels: https://wildlife.utah.gov/gslep/about/water-levels.html ; natural level study https://core.ac.uk/download/32558047.pdf
- Bison history: https://wildlife.utah.gov/gslep/wildlife/bison.html
- Lake Bonneville chronology: https://pubs.usgs.gov/publication/70033872 ; UGS PI-39 https://ugspub.nr.utah.gov/publications/public_information/PI-39.pdf ; Provo shoreline https://pubs.usgs.gov/publication/70188884
- Great Salt Lake wetlands and ESD example: https://edit.jornada.nmsu.edu/catalogs/esd/028A/R028AY025UT
- Bingham Canyon dimensions: https://www.e-education.psu.edu/mng230/node/876 ; https://www.sltrib.com/news/environment/2025/09/04/copper-mining-kennecott-could-go/
- 3DHP transition: https://www.usgs.gov/3dhp
- Twin Peaks elevations: https://en.wikipedia.org/wiki/American_Fork_Twin_Peaks ; https://en.wikipedia.org/wiki/Broads_Fork_Twin_Peaks
