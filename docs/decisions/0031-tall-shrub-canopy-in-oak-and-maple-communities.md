# ADR 0031: Tall shrub canopy (3 to 6 m) in oak and maple communities belongs to `shrubs`

**Status:** Proposed (drafted by shrubs for the lead; trees-conifer (forest1) agrees with points 1 to 5, 2026-12-12)
**Date:** 2026-12-12
**Affects:** `trees-conifer` (the stand's cover input), `shrubs` (placement), `geology` (`C.cover` and `geology.rock`.w, ADR 0025 decisions 7 and 8), `data-pipeline` (lidar_canopy v2), `ecology` (community per cell)

## Context

The lidar canopy product (data-pipeline-0011) splits each 38 m cell's 1 m columns at 3 m. Anything taller with multiple returns is "tree", and 0.5 to 3 m is "shrub". The conifer stand takes "tree" as its crown cover where lidar measured it (ADR 0025 decision 7), and draws conifers there.

On the Wasatch foothills, Gambel oak and bigtooth maple thickets are commonly 2 to 6 m tall (ecology README, UNVERIFIED), and maple in ravines grows taller. Their upper part therefore lands in "tree", and the stand draws dark conifer crowns where the photos show broadleaf thickets. Gambel oak communities cover 375 km^2 of the Dive AOI and bigtooth maple ravine woodland 262 km^2 (LANDFIRE BpS, ecology-0003), most of it in the valley's view. vv014's lower slopes are those thickets: lit vegetated pixels measure 37.9 / -9.9 / +14.9 L*a*b* in the photo against 47.2 / -5.8 / +15.4 in the engine, with no thicket structure.

lidar_canopy v2 (data-pipeline-0012, forest1) adds a height histogram per cell: shares of 0.5-1, 1-2, 2-3, 3-6 and over 6 m. The first three sum to `shrub` and the last two to `tree`, exactly.

Measured on v2 (forest1, 2026-12-12; 6,997 valid class 1 cells, all from the 2013 flight), shares of 1 m columns: 0.5-1 m 0.011, 1-2 m 0.048, 2-3 m 0.082, 3-6 m 0.149, over 6 m 0.097. So 61% of class 1's lidar "tree" cover (0.246) is 3 to 6 m. Other rock cells are alike (3-6 m 0.153, over 6 m 0.112). The rule therefore moves most of the measured tree cover in those cells, not a margin. Coverage: 23,353 of 77,875 front rock cells are valid (2013 stops near -111.75 and has holes south of about 40.61). Sources are not blended within a cell: on 4,917 cells where both are valid, the 2023 D23 flight differs from 2013 by tree +0.078, shrub +0.150, bare -0.228 (the source column is kept).

## Decision

1. **Ownership by community.** In cells whose ecology community is a broadleaf shrub community (LANDFIRE BpS Gambel Oak-Mixed Montane Shrubland 11070, 11071 and 11072; Bigtooth Maple Ravine Woodland 10120), the 3 to 6 m share is shrub canopy, drawn by `shrubs`. The over 6 m share stays tree cover. Elsewhere the 3 m split is unchanged.
2. **Where it is decided.** geology's field build applies the rule when it writes `C.cover`: the tree code becomes the over 6 m share in those communities, and the shrub share of the ground (decision 8) includes the 3 to 6 m share. The stand keeps reading tree cover from `geology.rock`.w with no code change. The community comes from ecology's field (ecology-0005) at build time, LANDFIRE BpS until then. Today `C.cover` exists only on rock-bearing cells. Wherever the stand later reads lidar tree cover outside them (the whole-front product, data-pipeline-0012), the same rule applies at the point the cover is written, so there is one rule, not one per consumer.
3. **Mixed cells.** A cell mixing a broadleaf shrub community with a conifer community (ecology's two-community mixture) splits its 3 to 6 m share by the mixture weights.
4. **Until `shrubs` draws clumps,** the 3 to 6 m share in those communities is still drawn by the stand (no gap appears), behind the field version that introduces the rule. The switch happens in the same field version that `shrubs` first reads, and it moves the stand's mean target as well as its cover (point 5).
5. **The stand's target** (forest1). On class 1 the stand pins the cell mean to f gap + (1 - f) a_rest and makes its crowns carry the whole rest, through a per-channel crown factor (0.5 to 2) and a view factor (0.25 to 4). With tree cover well below 1 - f, the crowns must be painted ever brighter until the factors clamp, which breaks rule 4. This is already partly true on v18: the class 1 rest share is about 0.40 against tree cover about 0.26. Measured on v18 at vv014 (forest1, stand debug mode 4): the crown factor clamps on 20.8% of class 1 pixels (18.6% in the face crop). The common factor then holds the cell mean by rescaling the rock ground too, so rule 4 holds but rock and crown colour are off on about a fifth of class 1. So point 5 applies before `shrubs` exists: until then the stand draws the non-tree rest as a ground term itself (trees-conifer task, forest1), and the crowns carry only the tree share. The stand already has its inputs: f is `geology.rock`.y and the measured tree cover is .w (ADR 0025 decision 7). From the switch, the target is f A_r + tree x crowns + (1 - f - tree) x the non-tree rest. That last part is drawn by `shrubs`' clumps and the ground, not by crowns. geology provides the non-tree rest share explicitly: it is 1 - f - tree from `C.cover`'s tree code and the cell's f, with the shrub share of it in the high byte (ADR 0025 decision 8). Where lidar measures the canopy top, the stand sizes conifer crowns from it (ADR 0025 decision 9); from the switch, that height is the over-6 m mean in oak and maple cells.

**Known bias.** Young Douglas fir and white fir regenerating under Gambel oak and in maple ravines are the usual succession on the Wasatch, most common on north aspects and toward the oak-fir transition around 2,000 to 2,300 m (forest1; no count yet). Rule 1 puts those 3 to 6 m conifers into shrub. Height alone cannot separate them.

**Not yet.** Split the 3 to 6 m class by evergreen share per cell from winter Landsat or Sentinel-2 NDVI (snow-free or low-snow scenes): oak and maple are leafless in winter, fir is not. Rule 1 holds until then. Also check the leaf season of the 2013 Wasatch L4 and 2023 D23 lidar flights: a leaf-off flight under-samples oak canopy in its returns.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Raise the global split to 6 m | Young conifers 3 to 6 m tall (common at timberline and in regeneration) would become shrubs. |
| Let the stand draw broadleaf crowns too | trees-conifer owns conifers; broadleaf thickets are clonal shrub masses with different structure and optics (S14), not single trees. |
| Separate by spectra (NDVI or the red edge in the satellite pixel) | 30 m pixels mix crowns, rock and grass; the community is a cleaner prior. Spectra can refine this later. |

## Consequences

- The stand draws fewer crowns on the oak and maple slopes, and `shrubs` must draw them before the switch (decision 4).
- `C.cover`'s meaning changes in those communities. The field version and the format note in ADR 0025 record it.
- Ecology's community map quality now affects tree cover directly. BpS is potential vegetation (it maps some of Red Butte's oak as maple ravine, data-pipeline-0013), so errors there move canopy between the two layers. Both are broadleaf shrubs, so the oak and maple confusion itself is harmless here.

## How we would know we were wrong

- Photos or NEON canopy height show conifers of 3 to 6 m common inside oak and maple communities (the stand would miss them).
- The vv014 lower-slope metrics (`shrubs/vv014_lower_de`, tan share) get worse after the switch.
