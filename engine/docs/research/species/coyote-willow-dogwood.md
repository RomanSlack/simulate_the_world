# Coyote willow (*Salix exigua*, SAEX) and redosier dogwood (*Cornus sericea*, COSE16)

Form: [`layers/trees-broadleaf/src/forms/coyote_willow_dogwood.rs`](../../../layers/trees-broadleaf/src/forms/coyote_willow_dogwood.rs). Not wired and not rendered in the engine.

**Measured**: the source gives it. **Derived**: sum shown. **Photo**: judged by eye from 38 open-licence iNaturalist photos in the box 39.8 to 42 N, 111 to 112.3 W (no scale bar, so sizes are rough). **Estimate**: judgement. "Bars" means read off a bar chart, about 0.1 of a unit.

## Coyote willow

| Quantity | Value | Kind | Source | Engine now | Form |
|---|---|---|---|---|---|
| Stems over 0.5 m, per m^2 | 2.7 and 3.75 in clones, 5.8 and 4.5 in small genets | measured, bars | [1] fig. 3b (axis printed "m^3", plots are 1 m^2) | 1.7 (12.5 stems on 7.5 m^2, 60% of the radius) | 4.2, over the whole patch |
| Tallest stem of a plot | 2.8 to 4.6 m; of a clone 3.0 and 5.4 m | measured, bars | [1] | 1.6 to 4.0 m | same |
| Height of the species | 3 to 15 ft (0.9 to 4.6 m), under 7 m | measured | [2] | | |
| Stem diameter 5 cm above ground | 2.9 to 4.1 cm | measured, bars | [1] fig. 3b | 2.4 cm at 2.8 m | 2.4 cm at 2.8 m |
| Diameter over height | 0.0085 to 0.011 | derived: basal area per stem 8.7 and 16.5 cm^2 is 3.3 and 4.6 cm, over 3.0 and 5.4 m | [1] | 0.0085 | 0.0085, +-20% (small end: the source's mean favours thick stems) |
| Old trees, Red Butte Canyon | 9.0 to 16.6 cm at breast height, mean 12.3 | measured, 10 chosen dominant trees | [3] | not drawn | not drawn |
| Clone area | up to 325 m^2; means about 106 and 118 m^2 | measured; derived: 285 stems / 2.7, 441 / 3.75 | [1] | none | `WillowClone`, mean 116 |
| Clone length | a few of 34 over 20 m, drawn out by floods | measured | [1] | none | 1.5 to 4 times as long as wide (estimate) |
| Open ground between clones | 5% and over 30% on two rivers | measured | [1] | | left to placement |
| Leaf length | 50 to 124 mm; 60 to 160; 2 to 5 in | measured | [2], [4], [5] | 90 mm | 87 mm nominal (middle of [2]), 67 to 119 mm as grown |
| Leaf width | 4 to 11 mm; 1/4 in | measured | [4], [5] | **11.7 mm** (0.13) | 6.1 mm (0.07) |
| Leaf reflectance R / G / B | 0.095 / 0.118 / 0.050; 90th percentile 0.104 / 0.129 / 0.071 | measured, *S. interior* and *S. alba* | [measured-optics.md](../measured-optics.md) | 0.071 / 0.098 / 0.026 (gloss off) | 0.084 / 0.109 / 0.051 |
| Why the 90th percentile | *S. exigua* keeps its silky grey hairs; *S. interior* is green | estimate | [2], [6] | | |
| Transmittance | 0.062 / 0.087 / 0.000 | measured, same leaves | measured-optics.md | 0.064 / 0.085 / 0.000 | measured |
| Lower side | 0.165 / 0.185 / 0.150 | estimate | | same | same |
| Bark | "gray, red or yellowish-brown", branchlets reddish brown | measured, words only | [5], [6] | 0.20 / 0.16 / 0.11 | same; twigs as lane winter (0.215 / 0.115 / 0.062), estimate |
| Bare lower stem | 0.4 of the height inside, 0.2 at the rim | photo | | crown on forks from 0.3 | `willow_patch` |
| Lean | 2 to 12 deg, straight | photo | | 11 to 27 deg from the centre | `willow_stems` |
| Leaf area index | not found; *S. gooddingii* 3.28 | measured, other species | [7] | 2.6 | 2.6 |
| Site | gravel bars and lower terraces, below 2,700 m | measured | [2] | | |
| Height above late summer water | 0.6 to 2 m for seedlings; sprouts reach the water line | measured (Mahoney 1998 in [2]); lower limit estimate | [2] | canyon lane: gone at 1.6 m | `WILLOW_ABOVE_M` 0 to 2 m |
| Leaves turn | from early September at Red Butte reservoir | measured | [3] | none | not in the form |

## Redosier dogwood

"Engine now" is the entry on `origin/swarm/canyon` (94c31182a); the swarm branch has none.

| Quantity | Value | Kind | Source | Canyon lane | Form |
|---|---|---|---|---|---|
| Height | 1 to 3 m; 7 to 10 ft | measured | [8], [9] | 1.0 to 2.6 m | 1.0 to 3.0 m |
| Crown width | 3 m or more; 10 to 15 ft | measured | [8], [9] | 1.35 h | 1.45 h (derived: 10/7 = 1.43, 15/10 = 1.5) |
| Stems per shrub | about 20 to 45 in four winter photos | photo | | 8 to 14 | 18 to 34 |
| Stems in pure stands | up to 10 per m^2 | measured (Meilleur 1994 in [10]) | [10] | 2.4 | 3.9 |
| Length of a leafy axis | 0.21 +- 0.21 m in the open, 0.37 +- 0.40 in shade | measured, Quebec | [10] table 2 | | 0.21 m at 2 m |
| Leaves per axis | 12.7 in the open | derived: 2.29 growth units x 5.55 leaves | [10] | | 12, in crossed pairs |
| Stem diameter | thickest axis 9.55 mm on shrubs of 2 m | measured, Quebec | [10] | 15 mm at 1.8 m | 6 to 15 mm at 2 m (estimate) |
| Growth | upright in the open; in shade stems lie down, root and rise again | measured | [10] | no arch | arch; one stem in five has layered (share: estimate) |
| Leaf length, width | 5 to 12 cm by 2.5 to 6.4 cm; 2 to 5 in by 1 to 2.5 in | measured | [8], [9] | 80 by 44 mm | 80 by 42 mm |
| Leaf stalk | 13 to 25 mm | measured | [8] | | same |
| Veins | about 5 pairs, curved | measured | [9], [11] | not drawn | not drawn |
| Leaf reflectance | 0.091 / 0.126 / 0.039 | measured | measured-optics.md | **0.091 / 0.126 / 0.039: the shader adds 0.02 gloss again** | 0.071 / 0.106 / 0.019 |
| Transmittance | 0.079 / 0.107 / 0.000 | measured | measured-optics.md | same | same |
| Flower heads | flat, 38 to 64 mm across, off-white, May to early June (Utah) | measured | [9], [11] | none | `heads`, 38 to 64 mm |
| Axes that flower | 0.10 in the open, 0.02 in shade | measured | [10] table 2 | | same |
| Fruit | white, 8.5 mm (1/3 in) [11] or 5 mm [9], late summer | measured, sources differ | | none | place of the head |
| Autumn leaves | red to purple | measured, words only; no spectrum found | [11] | | not in the form |
| Winter bark | 0.190 / 0.057 / 0.060 | derived from photos, below | | 0.135 / 0.040 / 0.030 | `DOGWOOD_BARK_WINTER` |
| Bark by season | purple-red in late summer, red in winter, green in spring | measured, words only | [11] | one colour | `DOGWOOD_BARK_SUMMER` 0.130 / 0.085 / 0.045 is an estimate |
| Leaf area index | not found | | | 3.4 | 3.4 |

Winter bark: red pixels of 12 photos (December to March, two of them mostly leaves), sRGB undone. Median G/R 0.31 and B/R 0.31. Red against the snow in the same picture (one photo, snow taken as 0.80): 0.14 for the median pixel, 0.24 for the brightest quarter; 0.19 is the middle. Camera tone curves are not removed, so trust the hue more than the brightness.

## What the tests hold

Seven tests pass (rustc on the pod): 1,500 seeds each for stems, 1,000 for clones, 40 to 60 for leaves, flowers and far means. The far-mean test was seen to fail on wrong constants. Seen from straight above at 2.8 m and 2.0 m:

| | Hidden share of the crown disc | Mean reflectance of what hides it |
|---|---|---|
| willow | 0.60 | 0.092 / 0.113 / 0.056 |
| dogwood | 0.62 | 0.076 / 0.104 / 0.021 |

These hold no shadow: they are the unlit mean, not a canopy colour.

## Wiring

Not compiled in the crate. `pack` and `REDOSIER_DOGWOOD` exist only on `origin/swarm/canyon`, so take that branch first.

1. `lib.rs`: `pub mod forms;`, and in `forms/mod.rs`: `pub mod coyote_willow_dogwood;`
2. `species.rs`: put `COYOTE_WILLOW_ENTRY` at index 5 and `REDOSIER_DOGWOOD_ENTRY` at index 10 of `SPECIES`.
3. `crown.rs`:

```rust
fn grow_thicket(species: u8, variant: u32, h: f32) -> Crown {
    let seed = [crate::LAYER_ID as u32, 900 + species as u32, variant, crate::GENERATOR_VERSION];
    let t = if species == COYOTE_WILLOW { willow_patch(seed, h) } else { dogwood_clump(seed, h, false) };
    let v = Vec3::from_array;
    let chains: Vec<Branch> = t.stems.iter().map(|s| Branch { pts: s.pts.iter().map(|&p| v(p)).collect(), radii: s.radii.clone() }).collect();
    let mut bark: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for b in &chains {
            let keep = b.radii.iter().take_while(|&&r| r >= WOOD_MIN_R[l]).count();
            if keep > 1 {
                tube(m, &Branch { pts: b.pts[..keep].to_vec(), radii: b.radii[..keep].to_vec() }, WOOD_MIN_R[l], l);
            }
        }
    }
    let raw = t.blades.iter().map(|b| (v(b.pos), v(b.dir), v(b.nrm), b.size)).collect();
    let r = Vec3::new(t.radius_m, t.radius_m, 0.5 * h);
    pack(species, variant, h, (Vec3::Z * (0.5 * h), r), t.shoot_m, bark, 0.5 * h + 0.3, raw, &mut Rng::new(seed))
}
```

   In `library()`: `if matches!(species, COYOTE_WILLOW | REDOSIER_DOGWOOD) { grow_thicket(..) }` before the other two cases.
4. `WOOD_MIN_R[0]` is 4.5 mm in radius. Dogwood stems are 3 to 7.5 mm at the foot, so much of the red wood would be cut off: use 2 mm for these two species.
5. Winter: `DOGWOOD_BARK_WINTER` for bark and twigs in lane winter's bare-twig colours. In leaf: `DOGWOOD_BARK_SUMMER`.
6. Flower heads have no record type yet. Smallest path: one level disc per head, in June only.
7. Placement: `WillowClone::contains(along, across)` gives the hard edge; patches side by side at 0.8 of their diameter close the thicket.

Cost: about 62,000 leaves per willow archetype against about 37,000 today, because real leaves are half as wide. `blade_w: 0.09` (7.8 mm, still inside [4]) lowers the count only if `WILLOW_LEAVES` goes from 24 to 19 with it.

## Not found

Leaf area index of either species, stems per dogwood shrub in a survey, a bark or autumn leaf spectrum of dogwood, Wasatch stem counts. FEIS, Flora of North America and USGS NVCS refused automated reading, so nothing here rests on them.

## Sources

1. Douhovnikoff, McBride and Dodd 2005, *Salix exigua* clonal growth and population dynamics in relation to disturbance regime variation, Ecology 86(2), [eScholarship](https://escholarship.org/uc/item/3tk1b40d). Two California rivers.
2. USDA NRCS plant guide, coyote willow, [PDF](https://plants.sc.egov.usda.gov/DocumentLibrary/plantguide/pdf/pg_saex.pdf).
3. Hultine et al. 2010, Ecological Applications 20(2), Red Butte Canyon, Salt Lake City, [PDF](https://collections.lib.utah.edu/dl_files/89/8c/898c00d42a719b8496b304a225151ccd14d3d60a.pdf).
4. Native Plant Trust, [*Salix exigua*](https://gobotany.nativeplanttrust.org/species/salix/exigua/).
5. University of Arizona, Yavapai County, [*Salix exigua*](https://yavapaiplants.extension.arizona.edu/salix-exigua).
6. USDA NRCS fact sheet, sandbar willow, [PDF](https://plants.sc.egov.usda.gov/DocumentLibrary/factsheet/pdf/fs_saex.pdf); hair of the two forms: [Wikipedia](https://en.wikipedia.org/wiki/Salix_exigua).
7. Nagler et al. 2004, lower Colorado River, [abstract](https://opus.lib.uts.edu.au/handle/10453/8879).
8. USDA Forest Service, *Cornus sericea*, [Treesearch 13287](https://research.fs.usda.gov/treesearch/13287) (abstract).
9. Utah State University Extension, redosier dogwood, [PDF](https://extension.usu.edu/iron/files/Redosierdogwood.pdf).
10. Charles-Dominique et al., architecture of *Cornus sericea* in open and closed canopy, Quebec, [PMC2814749](https://pmc.ncbi.nlm.nih.gov/articles/PMC2814749).
11. Utah State University, [tree browser](https://extension.usu.edu/treebrowser/catalog/dogwood-red-osier-red-stemmed).

Photos of note (iNaturalist observations): willow 370823794 (Jordan River), 178774192, 107708602 (bare stems); dogwood in winter 266101622 (snow), 200403359, 420290027 (closed thicket), 330352558; fruit 308768111.
