# Layer: Conifers (`trees-conifer`)

**Maturity:** M1 (Specced). Crate `stw-trees-conifer` holds the growth simulation (`growth@1` = S5, `growth@2` = S5b/S5c changes plus the trees-conifer-0002 climb, `growth@3` = growth@2's engine with measured needle area, stems sized from foliage and refitted neighbour shading, trees-conifer-0009) behind world-state's `Sim`, and evaluation-only measurement and renders; nothing renders in The Dive yet. Spikes: S5 ([spikes/s5-tree-growth](../../spikes/s5-tree-growth/README.md), growth cost and replay), S5b ([spikes/s5b-conifer-realism](../../spikes/s5b-conifer-realism/README.md), realism score and first climb) and S5c ([spikes/s5c-crown-density](../../spikes/s5c-crown-density/README.md), crown density).
**Bands:** B1-B6. B1 only through `ecology`'s far-field material baked from this layer's trees; B2 to B5 as geometry; B6 handed to `micro-plant` on this layer's needle and bark surface lattices.
**Depends on:** `ecology` (`PlantInstance`: species, age, target height and crown radius; local stand density), `procgen-core` (`seed4`, `ObjectKey`, `PartKey`, `generator_version`), `world-state` (`EventView`, `Sim` trait, `Summary`), `terrain` (ground height and slope under the stem), `render-core` (cluster raster, compute splat, material resolve), `core-coords` (`SimTime`). Later: `wind` and `plant-motion` (skeleton for sway), `snow-ice` (snow load), `materials` (needle and bark BSDFs).
**Depended on by:** `ecology` (crown area, gap fraction, far-field bakes), `world-state` (the `trees-conifer/growth@N` simulation for promoted trees, Two Trees), `micro-plant` (needle and bark surface lattices at B6), `ground-litter` (needle, cone and branch fall), `plant-motion` (skeleton), `sound-wind` (needle-crown roughness), `bench`.

## Purpose

`trees-conifer` makes every conifer in the world: the shape of each tree from its stem to its needles, how it grew, what damage and dead wood it carries, and how it looks from 10 km to the stomata on one needle. It owns the five Wasatch conifers first (subalpine fir, Engelmann spruce, Rocky Mountain Douglas fir, limber pine, white fir), then the junipers and the rest of the planet's conifers. It owns two generators that share one species model: a **growth simulation** (year by year, light-driven, deterministic) used for promoted trees and to build an **archetype library**, and a **base generator** that instances that library for the 10^5 trees per km^2 nobody has promoted.

It is **not** responsible for: where trees stand, which species, how old and how large (`ecology` decides, procgen-core supplies keys); broadleaf trees (`trees-broadleaf`); wind motion (`plant-motion`, on this layer's skeleton); BSDF models (`materials`; this layer supplies parameters); epidermal cells and stomata geometry below about 1 mm (`micro-plant`, on this layer's lattice); fallen needles and logs on the ground (`ground-litter`); the event log and replay scheduling (`world-state`).

## What reality looks like

Sources are keyed at the end of this section. Every number has a source or is marked UNVERIFIED or computed.

### The species and where they grow in the Wasatch

| Species (code) | Utah elevation | Mature size | Crown | Longevity | Shade tolerance |
|---|---|---|---|---|---|
| Subalpine fir, *Abies lasiocarpa* (AF; Rocky Mountain trees are var. *bifolia*) | usually 2,743 to 3,353 m in UT/WY/CO, down to 2,438 m, timberline 3,505 m [S-AF] | 14 to 30 m, DBH 30 to 61 cm [S-AF] | "long, narrow conical crown terminating in a conspicuous spikelike point" [S-AF]; broader, bullet-shaped when old or dry [F-AF] | usually 150 to 200 yr [S-AF] | very tolerant [S-AF] |
| Engelmann spruce, *Picea engelmannii* (ES) | 2,743 to 3,353 m; 2,896 to 3,353 m on Utah plateaus [S-ES] | dominants 14 to 40 m, DBH 38 to 76 cm [S-ES] | narrowly conic [FNA via GDB]; crown 50 to 70% of height in stands [F-ES] | dominants 250 to 450 yr [S-ES] | tolerant [S-ES] |
| Rocky Mountain Douglas fir, *Pseudotsuga menziesii* var. *glauca* (DF) | 1,525 to 3,050 m; pure stands on north slopes 1,500 to 2,400 m [F-DF] | interior trees 30 to 37 m, DBH 38 to 102 cm [S-DF] | narrow to broadly conic, flat or irregular with age; open-grown trees keep branches over the whole bole [GDB, F-DF] | rarely over 400 yr [S-DF] | intermediate [S-DF] |
| Limber pine, *Pinus flexilis* (LM) | 1,830 to 3,540 m [F-LM] | rarely over 15 m [F-LM]; the largest known tree is on a ridge south of Snowbird: 18.6 m tall, DBH 244 cm, crown spread 14.6 m [GDB] | conic becoming rounded, trunk straight to contorted, often multi-stemmed, krummholz near timberline [GDB, F-LM]; multi-stem clumps at 45% of locations in CO/WY stands [SR00] | to 1,697 yr (crossdated, Wasatch) [GDB] | intolerant [S-LM] |
| White fir, *Abies concolor* var. *concolor* (WF) | 1,500 to 2,800 m [F-WF] | rarely over 38 m or 0.9 m DBH [F-WF] | spirelike, flat-topped with age; Rocky Mountain variety broader [GDB, F-WF] | 300 to 400 yr [F-WF] | tolerant [S-WF] |

Junipers (Rocky Mountain juniper, Utah juniper) are listed for this layer in LAYERS.md. They are scale-leaved, low-forking, irregular trees to about 12 to 14 m [GDB] with a different organ set (scale leaves 1 to 3.5 mm, berry cones) and no whorled architecture, so they are scoped as a second phase (Open questions 1).

**The Dive lands at timberline.** Twin Peaks (3,476 m) sits at the subalpine fir timberline (3,505 m [S-AF]). There AF and ES grow as krummholz 1 to 2 m high, AF often layering and flagged with branches only on the leeward side [S-AF, F-AF, S-ES]. The trees nearest the landing are therefore the least "textbook" conifers in the valley: wind-shaped mats and flagged spires, not 20 m spires.

### Architecture and allometry

- **Architectural model.** Conifers have only four recognised architectural models (Tomlinson 1983 [T83]); Massart's model is "rhythmic growth of a radially symmetrical orthotropic axis (vertical trunk) that produces tiers of first-order plagiotropic (branch) axes" [T09]. *Abies*, *Picea* and *Pseudotsuga* fit Massart and *Pinus* Rauh (orthotropic branches); both assignments are standard textbook statements but UNVERIFIED against a primary source in this spec.
- **Branch habit.** AF: "Primary branches stiff, whorled at right angles to axis"; WF: "diverging from trunk at right angles, the lower often spreading and drooping in age"; ES: "spreading horizontally to somewhat drooping"; LM: "spreading to ascending, often persistent to trunk base" (FNA via [GDB]). Branches per whorl and interwhorl branches: UNVERIFIED for all five (Gilmore and Seymour 1997 model per-whorl live branch counts for *A. balsamea*; numbers not retrieved). Branching angles of Norway spruce growth units are mostly 40 to 70 degrees, about 90% under 70 [Fab] (proxy for *Picea* higher-order branching).
- **Height vs diameter** (FVS Utah variant [FVS]): HT(ft) = 4.5 + exp(B1 + B2 / (DBH(in) + 1)), with (B1, B2) = AF (4.4717, -6.7387), ES (4.5293, -7.7725), DF (4.5879, -8.9277), WF (4.3008, -6.8139); limber pine uses whitebark pine's (4.1920, -5.1651). At DBH 30 cm this gives AF 17.0 m (computed).
- **Crown width** (Bechtold 2004 [B04], stand-grown trees of DBH >= 5 in): LCW(ft) = b0 + b1 D(in) + b2 D^2 with AF (3.9629, 0.6469, 0), CV 26%; ES (5.1218, 0.5547, 0); DF (5.7753, 1.0639, -0.0109); LM (4.0181, 0.8528, 0); WF (4.4965, 0.9238, -0.0120). Combining with the FVS height curve, crown width / height at DBH 30 cm is AF 0.21, ES 0.21, DF 0.31, WF 0.29 (computed; LM not meaningful because FVS uses whitebark heights).
- **Height growth.** AF grows under 2.5 cm/yr for its first 10 to 15 years and reaches 1.2 to 1.5 m in 20 to 40 years; 1.2 to 1.8 m trees of 35 to 50 years are common under canopy [S-AF]. ES seedlings are 15 to 20 cm at 10 years naturally, 1.2 to 1.5 m at about 20 years in sun [S-ES]. Site index ranges (ft): AF 50 to 90, ES 40 to 100 (base 100 yr breast-height age), DF 30 to 70 (base 50), WF 40 to 80, LM 20 to 50 [FVS]. Shoot length falls by 31.8 cm per km (ES) and 28.2 cm per km (AF) of elevation between 3,018 and 3,465 m (Hansen-Bristow 1986, via [SR00]); LM shoots extend only 0.6 to 1.9 cm/yr [SR00]. Interannual variability of leader growth: UNVERIFIED (no published CV found).
- **Crown ratio and pruning.** Open-grown AF keep branches to the ground; overstory AF are clear for 20 to 30% of their height; "lower limbs persist after death" [F-AF, S-AF]. ES "does not prune well naturally" [S-ES]. DF retains low branches even when shaded out [F-DF]. Dead branches are therefore a normal, visible part of every Wasatch conifer, not damage.
- **Leaf area** (Kaufmann, Edminster and Troendle 1982 [KET82], Colorado, full text read 2026-12-11): total (all-sided) needle area AF 0.343 DBH^2 = 0.437 x basal area (cm^2), R^2 0.975, 12 trees to 49.8 cm DBH and 30.2 m; ES 0.379 DBH^2; by height AF TLA = -11.574 H + 1.364 H^2 (m^2, m; R^2 0.974). Total / projected needle area 3.21 for AF and ES, with projected area measured on **unflattened** needles (flattened needles give about 2.3, Gholz et al. 1976 as quoted there); specific leaf area AF 8.859, ES 9.996 m^2 per kg; spruce-fir stand total LAI 40 to 45. Largest AF sampled: sapwood 363 cm^2 of 1,947 cm^2 basal area (19%), so most of an old AF stem is heartwood. A 30 cm AF carries about 309 m^2 of total needle area, 96 m^2 projected (computed). Leaf area per sapwood area at 1.37 m: AF 1.88, ES 0.72, lodgepole pine 0.44, aspen 0.19 m^2 total per cm^2 (Kaufmann and Troendle 1981 [KT81]; these four values are in the abstract, the paper's tables were not retrieved).
- **Needle area per shoot length (AF):** 101 needles per 5 cm of current-year sun shoot (20.2 per cm) and 16.7 cm^2 projected needle area on the about 5 cm of shoot in the cuvette, so **3.34 cm^2 per cm = 0.0334 m^2 one-sided per m** (computed); ES 108 per 5 cm (21.6 per cm), 12.9 cm^2 (Sanchez, Hughes and Smith 2016 [San16]: saplings under 1.5 m at treeline, 3,240 m, Snowy Range WY; STAR 0.439 AF, 0.376 ES). Independent check: 34.0 +- 3.1 cm^2 per 10 cm of 1-year shoot, 12 mid-canopy sun shoots of 5 to 10 m trees at 2,965 to 3,256 m, same range (Brodersen, Germino and Smith 2006 [BGS06]). [BGS06] calls it total area but computed it as needles per cm x single-needle area; at about 20 needles per cm that is 17 mm^2 per needle, the one-sided area of a 15 x 1.3 mm needle, so it is one-sided (computed check). Implied needle: 16.5 mm^2 one-sided, at the short end of var. *bifolia*'s 11 to 25 x 1.25 to 1.5 mm. Smith, Schoettle and Cui 1991 [SSC91] measured AF sun shoots at total / projected 2.5 (needles detached and laid flat) and total / silhouette 5.1 (STAR 0.20). **Caveats:** both values are sun shoots; shade shoots carry fewer needles per length (Carter and Smith 1985, abstract), so 0.0334 is an upper bound for the crown interior. [San16]'s projected method is cited to Hughes et al. 2015 (not retrieved); if it is flattened like [SSC91], converting with KET82's 3.21 overstates total area by about 28% (3.21 / 2.5). The layer uses 0.0334 and 3.21 for growth@3 stem area and the leaf-area check, the same conversion as the KET82 check it is compared with.
- **Shoot silhouette per length (AF):** [San16] give STAR 0.439 (AF) and 0.376 (ES), measured on the same shoots as the needle area above. It must be relative to projected (one-sided) needle area: the spherical mean silhouette of any convex needle is a quarter of its all-sided area, so a silhouette over all-sided area cannot exceed 0.25 (computed). Silhouette per metre of sun shoot: 0.439 x 0.0334 = 0.0147 m^2/m (1.47 cm); [SSC91] (STAR 0.20 of total, total / projected 2.5 on flattened needles) gives 0.0164 m^2/m (computed, assuming the same needle area). The evaluation render draws each foliated shoot as a capsule; a capsule of diameter d seen from random directions covers (pi / 4) d per metre, so the capsule matching a 1.47 cm mean silhouette is **1.87 cm** wide (computed). S5c's render drew 0.28 x 0.0334 x 3.21 = 3.0 cm (STAR 0.28 applied to all-sided area, no source for 0.28), 1.6x too wide. Since trees-conifer-0010 the realism score uses 1.87 cm. Shade shoots carry fewer needles per length but clump less (Carter and Smith 1985, [St99]); the net silhouette change is UNVERIFIED, so one width is used throughout.
- **Damage and form.** Multiple stems in LM mostly follow apical meristem damage or seed caches [F-LM]; AF spike tops from fir broom rust, DF spike tops from dwarf mistletoe [F-AF, F-DF]; krummholz and flagging at timberline (above).

### Needles, stomata, cones, bark

| Species | Needle | Stomata | Seed cones | Bark young to old |
|---|---|---|---|---|
| AF | flat, notched to rounded tip; 11 to 31 x 1.25 to 2 mm, var. *bifolia* 11 to 25 x 1.25 to 1.5 mm (Hunt 1993 via [GDB]) | lower surface 3 to 5 lines each side of the midrib; upper surface 3 to 6 rows at midleaf, more toward the apex [GDB]; stomatal apparatus 34.2 x 26.8 um, guard cell 10.6 um wide [L16] | erect, dark purple-blue, 5 to 12 x 2 to 4 cm, upper crown [GDB, F-AF] | grey, thin, smooth with resin blisters, later furrowed and scaly; thin even when old [GDB, S-AF] |
| ES | 4-angled, rigid, 16 to 30 (35) mm [GDB] | on all surfaces [GDB]; rows per face UNVERIFIED | violet to purple ripening buff-brown, 3 to 7 cm, upper crown [GDB, S-ES] | thin greyish-brown, later purplish-brown loose scales [F-ES] |
| DF | flat, grooved above, 15 to 30 (40) x 1.2 to 1.5 mm [GDB] | lower surface only (two white bands) (Apple et al. 2000, abstract; band count from extension pages, UNVERIFIED); apparatus 30.1 x 22.9 um [L16] | 4 to 7 cm with exserted three-pointed bracts [F-DF, GDB] | smooth with resin blisters, then thick corky bark from about age 40: 2.5 cm at 30 cm DBH, 6 cm at 60 cm [F-DF] |
| LM | 5 per fascicle, 3-sided, 3 to 7 cm x 1 to 1.5 mm [GDB]; 8.0 to 21.9 fascicles per cm of twig [SR00] | strong pale bands on the inner faces [GDB] | 7 to 15 cm, yellow-brown, resinous [GDB] | light grey smooth, then dark brown plates, to 5 cm at the base [GDB, F-LM] |
| WF | flat, mostly 2-ranked, (2) 4 to 6 cm x 2 to 3 mm [GDB] | upper surface about 12 (7 to 18) rows at midleaf, lower 4 to 8 each side of the midrib [GDB] | erect, 7 to 12 cm, olive-green to brown, uppermost crown [GDB, S-WF] | smooth grey blistered, then thick deeply furrowed, to 18 cm [GDB, F-WF] |

- **Needle retention:** LM maximum leaf life span 4.4 to 9.8 years, rising with elevation as LL = 0.002 elev(m) + 1.641 [SR00]; AF, ES, DF, WF UNVERIFIED (genus *Abies* "up to 16" years, Reich et al. 2014, snippet only).
- **Needle density** per cm of shoot: LM about 40 to 110 needles/cm (computed from [SR00] fascicles); AF 20.2 and ES 21.6 needles/cm on sun shoots [San16] (Leaf area above); DF, WF UNVERIFIED. Stomatal density falls with elevation in DF, AF, ES (Hultine and Marshall 2000, abstract) and rises with irradiance in AF and ES (Youngblood and Ferguson 2003, abstract); absolute values UNVERIFIED except LM's elevation regression [SR00].
- **Shoot clumping:** total / projected needle area of Norway spruce shoots 3.0 to 4.0, shade shoots up to 3x more silhouette area per needle mass than sun shoots (Stenberg et al. 1999 [St99]). This is why a conifer crown is darker and more porous than its leaf area suggests: needles shade each other inside a shoot.

### What the camera resolves (1920x1080, 60 degree vertical FOV, 935 px per radian; computed)

| Part | Size | 1 px at | 8 px at |
|---|---|---|---|
| 14 m tree | 14 m | 13 km | 1.6 km |
| Crown diameter | 4 m | 3.7 km | 470 m |
| First-order branch | 1.5 m | 1.4 km | 175 m |
| Foliage spray | 5 cm | 47 m | 5.8 m |
| AF needle length | 25 mm | 23 m | 2.9 m |
| AF needle width | 1.5 mm | 1.4 m | 0.18 m |
| Stomatal band | about 0.4 mm (UNVERIFIED, from 3 to 5 rows at about 80 um) | 0.37 m | 47 mm |
| Stoma | 34 um | 32 mm | 4 mm |

A real 80-year AF of DBH 30 cm carries about 309 m^2 of total needle area, so with 20 x 1.4 mm needles (2.8 x 10^-5 m^2 one-sided) about 3.4 million needles (computed). Needles are never stored: they are generated from shoots at render time.

### Sources

[S-AF], [S-ES], [S-DF], [S-WF], [S-LM]: USDA *Silvics of North America*, Agric. Handbook 654 (research.fs.usda.gov/silvics/...). [F-AF] Uchytil 1991, [F-ES] Uchytil 1991, [F-LM] Johnson 2001, [F-WF] Zouhar 2001, [F-DF]: USFS FEIS species reviews. [GDB]: Earle, *Gymnosperm Database* (conifers.org), quoting *Flora of North America* vol. 2 (1993: Hunt for *Abies*, Taylor for *Picea*, Lipscomb for *Pseudotsuga*, Adams for *Juniperus*). [B04] Bechtold 2004, *West. J. Appl. For.* 19(4): 245-251. [FVS] USDA FS, *Utah (UT) Variant Overview of the Forest Vegetation Simulator*, rev. 2021. [KET82] Kaufmann, Edminster and Troendle 1982, USDA FS Res. Pap. RM-238. [KT81] Kaufmann and Troendle 1981, *Forest Science* 27: 477-482. [San16] Sanchez, Hughes and Smith 2016, *J. Plant Ecol.* 9(6): 762-772 (academic.oup.com/jpe/article/9/6/762). [BGS06] Brodersen, Germino and Smith 2006, *Arct. Antarct. Alp. Res.* 38(1): 34-41. [SSC91] Smith, Schoettle and Cui 1991, *Tree Physiol.* 8: 121-127 (research.fs.usda.gov/treesearch/48377). Carter and Smith 1985, *Plant Physiol.* 79: 1038-1043 (abstract only; full text behind a bot check). KET82 full text: fs.usda.gov/rm/pubs_series/rm/rp/rm_rp238.pdf. [SR00] Schoettle and Rochelle 2000, *Am. J. Bot.* 87: 1797-1806. [L16] Lacourse, Beer and Hoffman 2016, *Rev. Palaeobot. Palynol.* 232: 140-150. [St99] Stenberg et al. 1999, *Plant Cell Environ.* 22: 1133-1142. [Fab] Fabrika et al. 2019, *BioResources* 14(1): 908-921. [T83] Tomlinson 1983, *American Scientist*. [T09] Tomlinson 2009, *Am. J. Bot.* Growth model literature: Palubicki et al. 2009 (ACM TOG 28(3)); Borchert and Honda 1984; Shinozaki et al. 1964 (pipe model). Literature gathered 2026-12-10; FNA pages were read through the Gymnosperm Database because efloras refused automated access.

## Growth simulation vs recipe trees (normative)

There are about 5 x 10^4 to 2 x 10^5 conifers per km^2 in subalpine stands ([world-state](../world-state/README.md)); S5 grows one 80-year fir in 0.39 s of one core and a competing 5x5 stand in 2.2 s on 16 threads. Growing every tree near the camera at flight speed is out of reach by four orders of magnitude, and a closed-form recipe (L-system or parametric tree) never reproduces the statistics a light-driven simulation produces (crown recession, shed and dead branches, asymmetric edge crowns). The layer therefore uses **one species model and three uses of it**:

| Use | What | When it runs | Identity |
|---|---|---|---|
| **Growth simulation** `trees-conifer/growth@N` | S5/S5b model: annual Borchert-Honda vigour, shared light grid, shedding with persistent dead wood, reiteration, weather, leader damage. CPU, integer state, ADR 0008 rules. Implements world-state's `Sim` | Promoted trees only (world-state tiers P0 to P2): bookmarks, edits, Two Trees, bench | The event's target `ObjectKey`; result is a `Skeleton` plus `Summary` |
| **Archetype library** `trees-conifer/library@N` | Trees grown by `growth@N` offline, keyed by (species, site class 3, competition class 3: open, edge, closed; age class 8; variant 32). Each archetype stores its `Skeleton` (compact format, S5: 0.59 MB per 80-year tree after zstd) and a prebuilt cluster DAG | Pipeline time; rebuilt and hash-checked by the bench | `hash(library version, class, variant)`; a pure function of code, so not an authored asset (ADR 0003) |
| **Base generator** (every unpromoted tree) | Pick an archetype for an `ecology` instance and fit it: archetype = argmin over the class's variants, in `seed4` order, of crown-area mismatch to the instance target; vertical scale = target height / archetype height (0.85 to 1.15, else the next age class); horizontal scale within +-10% to honour the target crown radius; yaw from `seed4`; edge archetypes rotate their open side toward `ecology`'s local gap direction | Per frame, GPU, absolute in (key, instance) | The instance's `ObjectKey`; same tree from every view and visit |

Consequences and rules:

1. **Statistics flow from the simulation.** Recipe trees are grown trees, so the base world inherits the simulation's architecture statistics by construction. The bench checks it anyway (`trees-conifer/recipe_vs_grown_ks`).
2. **Repetition is measured, not assumed away.** With 32 variants per class, any 1,000-tree view shows each archetype about 30 times (computed for one class). Rotation and scaling hide it at B2 and B3; at B4 it may be visible. Metric `trees-conifer/repetition_index` (median best-match silhouette IoU between distinct visible trees, against the same statistic on reference forest photos). If it fails, add per-key deterministic modifiers (broken top, missing limbs, dead-branch pruning) before growing the library larger.
3. **Promotion changes what you see only through events.** An unedited tree is always its archetype (world-state promotion rule 9). A `grow` event replaces it by a simulated tree, which is an edit and may differ.
4. **Competition context.** `grow` events are hermetic and capture neighbours as parametric obstacles (world-state A7); the library grows edge and closed archetypes inside stands of their own class, so competition-shaped crowns exist in the base world too.
5. **Version pinning.** `growth@N` pins code, species tables, hash, numeric helpers and encoding (world-state section 5). `library@N` names the `growth@N` it was grown with plus its class table; a library bump changes how trees look, never where they stand or what species they are (ecology's `placement_version`).

## Representation per scale band

Distances for a 14 m tree at 1080p (table above). Every transition cross-fades in screen space over a range where both representations exist, and is measured by the S7 luma-step method.

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B1 (200 to 10 km) | No instances. `ecology`'s far-field kernels, **baked from this layer's archetypes** placed in canopy patches per community, cover bin and phenology bin (`ecology-0008`) | Library archetypes | At about 13 km a tree reaches 1 px; ecology's `ecology.tree` class has existed since 10 km |
| B2 (10 to about 1.5 km) | Per-instance **crown proxy**: an analytic crown (radius profile r(z) as 8 Q8 samples from the archetype, height, crown base, porosity at 4 view zeniths, mean colour) drawn by the compute splat rasterizer (S1b: compute raster wins at about 2 px) | Archetype summary plus instance fit | Proxy cross-fades to clusters between 12 and 8 px (about 1.1 to 1.6 km); `band_blend` published per cell so ecology removes the tree stratum from its material at the same weight |
| B3 (1.5 km to 100 m) | Archetype **cluster DAG**: stem and first-order branch tubes, each first-order branch's foliage as one or more **spray volumes** (slabs with prefiltered needle coverage from the shoots inside them, STAR-corrected) | Library cluster DAG, built offline (removes ARCHITECTURE section 6's runtime-hierarchy risk for trees) | Spray volumes split into shoot volumes where a branch exceeds about 8 px of thickness |
| B4 (100 to 1 m) | **Shoot volumes** (one prism per foliated shoot, coverage from needle count, length, width and STAR) beyond about 25 m; **explicit needles** generated per shoot by a mesh or compute pass inside about 25 m (a needle is 1 px long at 23 m); dead branches, cones, buds and bark relief as geometry | Skeleton (archetype or grown) plus needle model | Approached needle keeps its `PartKey` |
| B5 (1 m to 1 mm) | Hero needle: true cross-section (AF flat with midrib groove and notched tip, ES 4-angled, LM 3-sided), stomatal bands as shaded wax rows, translucency; bark: resin blisters, lenticels, scale relief; bud scales and resin | Needle and bark surface lattices (`PartKey` u, v) | At about 40 mm (S8's handoff distance) relief takes over from shading; below about 1 mm `micro-plant` draws stomata and cells on the same lattice |
| B6 (below 1 mm) | `micro-plant` renders guard cells, wax plugs and epidermis at positions this layer publishes (rows, spacing, density) | This layer's `needle_surface` | Terminal |

## Inputs

| From | What | Contract expected |
|---|---|---|
| `ecology` | `PlantInstance { key, offset, species, renderer, age_yr, height_mm, crown_r_mm, flags }` for `ecology.tree` (placement ownership: [ADR 0012](../../docs/decisions/0012-plant-placement-ownership.md), Proposed); stand density and a local gap direction (u8 binary angle) per placement cell | Ecology's instance contract; gap direction is a **new request** (Open questions 4) |
| `procgen-core` | `seed4`, `ObjectKey`, `PartKey`, `generator_version[trees-conifer]`; appearance seeds use this layer's id, never placement seeds | ADR 0006 point 6 |
| `world-state` | `EventView` (own events, state handle, summaries); `Sim` registration | world-state contract |
| `terrain` | height and slope at the stem anchor; tree base sits on the terrain surface, stems stay vertical (gravitropism), slope only affects the archetype's root collar | terrain outputs |
| `core-coords` | `SimTime` for age at the viewed date (time-slider) and season (cones, new shoots) | |
| Data (pipeline) | Species tables are code, sourced above; calibration data: FIA Utah plots (height, DBH, crown ratio), Bechtold and FVS equations, Kaufmann et al. leaf area | Evaluation and calibration only |

## Outputs (contract)

Crate `stw-trees-conifer` (CPU reference, simulation, library builder) and a Slang module (base generator, proxies, cluster emission, needles).

```text
enum Conifer { AbiesLasiocarpa, PiceaEngelmannii, PseudotsugaMenziesiiGlauca, PinusFlexilis, AbiesConcolor }   // u16 species ids from ecology's table

// skeleton: shared by archetypes and grown trees; tree-local integer micrometres (S5 encoding)
struct SkelNode { pos_um: [i32; 3], parent: u32, radius_um: u32, born: u16, order: u8, flags: u8 }   // flags: main, dead, reiterated, broken
struct Shoot    { node: u32, len_um: u32, needle_years: u8, sun_q8: u8 }                              // foliated shoot, needle model input
struct Skeleton { species: Conifer, nodes: [SkelNode], shoots: [Shoot] }

// per-tree summary: what coarse views and other layers may rely on (superset of world-state Summary)
struct TreeSummary {
  height_mm: u32, crown_radius_mm: u32, crown_base_mm: u32, dbh_mm: u16,
  leaf_area_cm2: u32,                // one-sided needle area
  profile_q8: [u8; 8],               // crown radius at 8 heights / crown_radius
  porosity_q16: [u16; 4],            // gap fraction through the crown at view zenith 0, 30, 60, 90 degrees
  colour: [f16; 3], bbox_mm: [i32; 6]
}
fn tree(instance: &PlantInstance, view: &EventView) -> TreeRef           // archetype id + fit transform, or grown state handle
fn summary(t: TreeRef) -> TreeSummary
fn crown_projected_area_mm2(t: TreeRef) -> u64                            // ecology/crown_area_contract_err
fn gap_fraction_q16(t: TreeRef, view_zenith_brad: u32) -> u16             // for ecology::canopy_gap_fraction
fn band_blend(cell: CellKey) -> u8                                        // ecology handoff weight per cell

// part keys (procgen-core PartKey.path, u64): organ kind (4 bits) | first-order branch (12) | shoot in branch (16) | needle in shoot (12) | spare
// surface lattices for B5 and micro-plant
struct NeedleSurface { len_um: u32, width_um: u16, thick_um: u16, section: Section, bands: [StomatalBand; 4], wax_q8: u8 }
struct StomatalBand  { face: u8, rows: u8, row_spacing_um: u16, offset_um: i16, stomata_per_mm: u16 }
fn needle_surface(p: PartKey) -> NeedleSurface      // stoma k of row r sits at (u, v) from seed4(p, r, k): micro-plant draws it there
fn bark_surface(p: PartKey) -> BarkSurface          // age-dependent: smooth blistered (AF young) to plates (LM, DF old)

// simulation (world-state)
impl Sim for Growth { id: "trees-conifer/growth@N", kinds: [grow, grow-stand, break-limb, fell, remove] }
// GPU
pass trees_conifer.generate   // proxies, cluster selection, shoot volumes, needles; writes render-core cluster and splat queues
```

Guarantees:

1. Same `ObjectKey`, `library@N` and `generator_version` give the same tree on every machine (discrete choices from integer hashing; ADR 0008 for the simulation).
2. Projected crown area of every representation is within 5% of the instance target (ecology's contract), and its `gap_fraction_q16` is within 0.03 of what the B4 geometry renders at that zenith.
3. Each band transition changes mean luma over a tree by at most 0.5 levels (8-bit) on the S7 method.
4. Needles, stomata and bark detail are never stored; they are pure functions of the skeleton and `PartKey`.
5. With an empty `EventView` the output is the pure base world (archetypes).

### Captured neighbours (contract with `world-state`, trees-conifer-0010)

A hermetic `grow` carries its non-promoted neighbours as `[dE_mm, dN_mm, height_mm, crown_r_mm, species, age_yr]` ([world-state section 10](../world-state/README.md)). Agreed meaning, the same text in both READMEs:

- `crown_r_mm` is the **crown-outline radius**: sqrt(A / pi), A the area of the crown's vertical projection outline, sampled as 16 equal azimuth sectors around the stem, each reaching its farthest foliated shoot end: sqrt(mean r_k^2) (`eval::arch::crown_outline_radius_m`). It is the quantity ecology's `PlantInstance.crown_r_mm` targets (crown area pi r^2, ADR 0012's crown-outline cover), so a capture copies the base-world instance and never grows the neighbour. `TreeSummary.crown_radius_mm` should mean the same from growth@4 on (growth@1 to @3 summaries report the farthest node; frozen). Measured on growth@3 trees at 80 years: farthest node / outline 1.20 in 2.5 m and 3.5 m stands, 1.11 open grown; 95th percentile foliage radius / outline 0.84 to 0.88.
- growth@1 to growth@3 were calibrated with the farthest-node radius; their replay depends only on the numbers in the event, so their hashes never change, but a tool authoring events for them should multiply the outline radius by about 1.2.
- **growth@4 candidate (`k09`, not adopted; mechanism in `growth::v2::Species`, off in every frozen table, a test pins that):** foliage mass = 200 m of shoot per m^2 of crown-outline area (measured: 0.53 to 0.71 mm per mm^2 of r^2 from age 30 to 80, open and stand, `k02`); radius back in time = min(captured radius, open-grown outline radius at that age) (growth@3's open trees: 0.08, 0.28, 0.69, 1.17, 1.66, 2.14, 2.62, 3.11 m at 10 to 80 years; flat beyond 80, not measured); crown base = clamp(0.8 - r / r_open(age), 0.1, 0.6) of height (read off the grow-stand profiles: foliage moves up as crowns are held narrow); the mass spread evenly over a cone 1.2x the outline radius (real crowns reach into the gaps a circle of equal area leaves). Centre-tree segments vs grow-stand, mean over 4 stand addresses: +16.9% at 2.5 m, -10.3% at 3.5 m (growth@3's cone +11.7%, -36.1%); 3.0 m: +1.1% (cone -19.8%); mean |error| 12.2% vs 23.4% over 9 stands; height within 2%. Not within 10% at both spacings. Two measured reasons: one centre tree is chaotic at about 8 points (a 0.5% mass change moved 2.5 m from +20.1% to +12.0%, `k10`), and closed stands still undershade (+17%): 40% more mass moves them only 3 points (`k08`), so the missing shade is geometry (crowns that interlock), not foliage amount. Next: a crown shape that reads the neighbour's neighbours (all captured), or capture a coarse crown profile per neighbour.

## Consistency with `ecology`'s far-field statistics (normative)

1. **Down:** ecology decides species, age and target size; this layer honours them (crown area within 5%, height within the 0.85 to 1.15 fit).
2. **Up:** the far-field material is baked from this layer's archetypes, not from satellite fits (ecology rule 5). When the library changes, the bakes are rebuilt in the same PR and `ecology/reflectance_err` is rerun.
3. **Gap fraction:** `ecology::canopy_gap_fraction` (used by `snow-ice` to hide snow under forest) aggregates this layer's `gap_fraction_q16` over realized instances below `L_real`; above it, ecology uses the bake.
4. **Grown trees fold up:** a promoted tree's `TreeSummary` replaces its archetype's in ecology's realized pages through world-state summaries.

## Budgets

The worst point is a low fast pass over closed spruce-fir forest (`stress-1000mph-100m` placed over the Big Cottonwood subalpine forest) and the B4 landing among krummholz.

- **GPU time: <= 1.0 ms p99** at the worst point, split: generation <= 0.30 ms (inside the 1.5 ms generation line, which after terrain 0.3 and ecology 0.25 leaves 0.95 ms for all plant layers), visibility and splat <= 0.45 ms (2.0 ms line), material resolve <= 0.25 ms (1.5 ms line, after water 0.4 and ecology 0.3). This takes part of the 0.9 ms the clouds split freed below 1 km for vegetation; the division between `grass`, `shrubs` and conifers needs the lead's decision when those specs exist (Open questions 6).
- **CPU:** no per-frame simulation. Cold replay of one promoted 80-year tree <= 1 s on one core (world-state failure criterion; S5 0.39 s idle; S5b 0.9 to 1.3 s on a heavily loaded machine). `growth@2` (207k segments, twice S5's) measured 2026-12-11 at load average 33 to 45 on 16 cores: 1.06 s of CPU time per replay (3 replays, 3.19 s user), 1.6 to 7.7 s wall; growth@1's Two Trees fir took 1.73 s wall in the same conditions (0.39 s idle in S5). Not verified on an idle machine; likely just over the line.
- **VRAM: <= 256 MB:** resident archetype clusters 128 MB, needle and shoot-volume transient buffers 64 MB, proxies and summaries 32 MB, grown-tree pool 32 MB.
- **Disk:** archetype library <= 3 GB per `library@N` (5 species x 3 site x 3 competition x 8 age x 32 variants = 11,520 archetypes; at S5's 0.59 MB per 80-year tree about 3.4 GB at full size, less for young classes; computed upper bound, to be measured).
- **Offline:** library build about 11,520 trees x 0.4 to 2 s = 1.3 to 6.4 core-hours (computed from S5 and S5b grow times).

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `trees-conifer/arch_score` (data accuracy) | `trees-conifer-specimen` (new: open-grown and stand trees per species at ages 40, 80, 150, grown headless): architecture statistics vs published ranges (FVS-UT height-diameter, Bechtold crown width, Kaufmann et al. leaf area per DBH^2, crown ratio, branch angle), S5b group A method | every metric inside its range (group score 100) | AF 80 yr open grown, `growth@3` (seed set 1, 4 trees, measured needle area 0.0334 m^2/m): 95.6, seed set 2: 95.3 (`growth@2` under the same measurement 90.2 / 89.8). Height/FVS 0.65 (range 0.75 to 1.1) is the one metric out of range; TLA/DBH^2 0.245 (0.24 to 0.45). See Log 2026-12-11 (trees-conifer-0009) |
| `trees-conifer/silhouette_score` (realism vs photos) | same specimens, orthographic side renders vs licensed reference photos (silhouette width profile, gap fraction by height third, boundary dimension, spectrum slope), held-out split, S5b groups S and I | >= 80 on held-out | AF, `growth@3` (14 photos, 6 held out; 4 trees per seed set): whole score 76.9 tune / 77.6 held out on seed set 1, 77.5 / 77.4 on seed set 2. `growth@2` scored with the same measured needle area: 75.4 / 76.2 and 75.7 / 76.2 (with the old 0.05 m^2/m leaf area: 77.2 / 78.1 and 77.6 / 78.1, not comparable). S 70.8 (growth@2 72.4): gaps 0.31 / 0.40 / 0.47 by third vs photos 0.28 / 0.35 / 0.40 (tune) and 0.22 / 0.35 / 0.42 (held out). Scored by `layers/trees-conifer/eval/score.py` on `conifer-eval measure` output |
| `trees-conifer/allometry_err` (data accuracy) | 10^4 placed instances per species in the AOI vs FIA Utah plots: height, DBH, crown ratio distributions, KS distance divided by plot-to-plot KS | <= 1.1 | not measured |
| `trees-conifer/needle_anatomy_err` (data accuracy) | B5 needle specimens: length, width, stomatal rows per band, stomata per mm vs the table above | inside published ranges | not measured |
| `trees-conifer/gap_fraction_err` (physics) | `trees-conifer-specimen`: rendered gap fraction at 4 zeniths vs Beer-Lambert with STAR clumping from the tree's own leaf area; and vs hemispherical-photo measurements when a dataset is found | <= 0.03 absolute | not measured |
| `trees-conifer/recipe_vs_grown_ks` (consistency) | library archetypes vs fresh growth runs of the same class: KS on branch angle, branches per whorl, crown ratio | <= 0.1 | not measured |
| `trees-conifer/lod_luma_step` and `ecology/crown_area_contract_err` (consistency) | `ecology-zoom` over spruce-fir and `dive-orbit-to-grass` | <= 0.5 levels per switch; <= 5% | not measured |
| `trees-conifer/repetition_index` (realism) | `valley-flyover` forest frames | not above reference forest photos | not measured |
| `trees-conifer/replay_hash` (determinism) | Two Trees log, 1/2/7/16 threads, two machines | identical | `growth@2` and `growth@3` golden fixtures (`tests/golden/growth2.*`, `growth3.*`: 2 trees, a `break-limb`, captured neighbours; state hashes at years 10, 40, 80): identical on 1, 2, 7, 16 threads and in a second process, one machine. Two Trees (`growth@1`) and growth@2 unchanged by growth@3 |
| `perf/trees_conifer_ms_p99` | `stress-1000mph-100m` over forest; Twin Peaks landing | <= 1.0 ms | not measured |

## Reference material for evaluation

- Licensed reference photos of open-grown and forest-edge AF and ES under `$STW_DATA/bench/refs/heldout/trees-conifer/` (gitignored), with a committed licence manifest in the S5b spike (`references-manifest.json`). Evaluation only: never textures.
- Measurements: FIA DataMart Utah plots; FVS-UT equations; Bechtold 2004; Kaufmann et al. 1981, 1982; Schoettle and Rochelle 2000; Lacourse et al. 2016; FNA vol. 2.
- Wanted: terrestrial lidar scans of subalpine fir and Engelmann spruce (branch angle, whorl and gap statistics), shoot-level STAR for AF and ES, needle retention by elevation for AF and ES, SEM images of AF needle stomatal bands (for `micro-plant`).

## Open questions

1. **Junipers.** Scale-leaved, no whorls, berry cones: a second species family inside this layer or its own module? Proposed: same skeleton and simulation, different organ generator, after the five needle conifers reach M2.
2. **Library vs per-key unique trees.** If `repetition_index` fails, is a library of 32 variants per class enough with deterministic modifiers, or does the base generator need per-key growth from a short cached simulation?
3. **Krummholz and flagging at Twin Peaks.** Needs wind direction and snow depth as simulation inputs (`weather`, `snow-ice`); layering (branches rooting) needs a ground contact rule. Required for the Dive's landing, the hardest trees in the valley.
4. **Edge orientation.** The base generator wants a local gap direction from `ecology`; not in ecology's contract yet.
5. **Wind and snow load.** `plant-motion` needs per-node stiffness; branch sag under snow changes the silhouette for half the year.
6. **Budget split among plant layers** for the 0.9 ms freed by clouds below 1 km (lead decision).
7. **Unverified numbers** that most affect looks: branches per whorl, needle retention for AF, ES, DF, WF; needles per cm for DF, WF and for AF and ES shade shoots (sun shoots are measured, [San16]); interannual leader growth variability; stomatal row spacing; shade-shoot silhouette per length for AF and ES (sun shoots measured, [San16]; resolved for the render in trees-conifer-0010: 1.87 cm capsules, see Leaf area).

## Implementation (stw-trees-conifer)

- `growth::v1` = `trees-conifer/growth@1`: spike S5 line for line (Two Trees, world-state-0005). Frozen.
- `growth::v2` = `trees-conifer/growth@2` (trees-conifer-0002): v1 plus S5b `ret` (14-year needles), S5c `shade` (bud vigour from `L (full + K) / (L + K)`, K = 10% of full light, judgment) and `fol` (retained foliage counts in a branch's light balance), plus up to 4 internodal first-order branches per leader shoot (climb, judgment: per-whorl and internodal counts are UNVERIFIED for AF). `Species::s5c()` reproduces spike S5c's final trees bit for bit (all 4 seed-set-1 hashes); `Species::s5()` reproduces S5. The `star` change is render only and lives in `eval::render`.
- `growth::v3` = `trees-conifer/growth@3` (trees-conifer-0009): growth@2's frozen engine with a new table, no engine code. Needle area 0.0334 m^2 one-sided per m of shoot ([San16], `NEEDLE_AREA_PER_M`, also the evaluation default), and stem and branch cross-sections from the foliage they carry at KET82's basal-area ratio, 0.437 / 3.21 = 0.136 m^2 one-sided per cm^2 (`LEAF_AREA_PER_STEM_AREA`, growth@2's `la_sa` path; new shoots keep growth@1's 1.2 mm minimum radius, which still thickens the trunk: mean DBH 38.5 cm with it, 30 cm with 0.6 mm in `d03`), and captured-neighbour foliage 918 mm per voxel (`NEIGHBOR_FOLIAGE_MM`, refitted below). `GrowthSimV3` (`sim_v3.rs`) is `GrowthSimV2` with this table: same kinds, params and state layout (magic `TCG2`), told apart by the `SimId`; `v3::decode_state` swaps the table in after growth@2's decoder (the light grid depends only on the voxel size, which a test pins). Golden fixture `tests/golden/growth3.*` (same events as growth@2's, `sim` growth@3), `tests/growth_v3.rs`.
- `GrowthSimV2` (`sim_v2.rs`) accepts `grow`, `break-limb` (`whorl`, `limb`: the k-th first-order limb on the stem nodes of that year; orphaned if missing) and `remove`. Two breaks commute when their whorls differ. `register_all` registers both versions; saved worlds name the version they were grown with.
- State encoding magic `TCG2`; integer positions, f32 radii and f64 bud directions as bit patterns; `state_hash` is BLAKE3 of it. A source test rejects `mul_add` and libm calls in both growth modules.
- `eval` (measurement only, never hashed): S5c's architecture statistics and orthographic side renders, ported. `conifer-eval measure <tag> [--seeds 2] [--s5c | --base growth@2] [--set k=v]` (growth@3's table by default) writes `$STW_DATA/trees-conifer/measure/<tag>`; `python eval/score.py score <tag> [--log ...]` scores it against S5c's reference statistics (photos stay under `$STW_DATA`) and appends to `experiments.jsonl`. `conifer-eval compare` fits captured-neighbour shading against a 5x5 grow-stand; `eval/chart_trunk.py` draws the trunk-check chart. CPU only; no GPU.
- Captured neighbours: growth@1 and growth@2 use 306 mm of shoot per voxel (fitted on S5's tree); growth@3 uses 918, refitted with `conifer-eval compare` on growth@3 grow-stands (centre of 5x5, 80 years). Segments error vs the stand: +6.4% at 2.5 m spacing, -34.6% at 3.5 m (306: +57.9%, -16.4%); height within 1.5%. On 9 stands (4 addresses at 2.5 and 3.5 m, one at 3.0 m, trees-conifer-0010) the cone's means are +11.7% at 2.5 m and -36.1% at 3.5 m: the uniform cone's mass grows as r^2 h, while a tree's true foliage saturates (0.5 to 0.7x the truth at 40 years, 2.7 to 3.2x at 80, `k02`). See "Captured neighbours" below for the contract and the growth@4 candidate.
- Evaluation ruler (trees-conifer-0010): `Optics::shoot_width_m` draws shoots 1.87 cm wide (Leaf area above); `--set legacy_star_pm=280` restores S5c's 3.0 cm and reproduces every earlier score exactly (`e00`). `eval/refs.py` segments S5c's 14 reference photos (and checks they reproduce `refstats-s5c.json`) plus this layer's additions in `eval/references-tc0010.json` into `refstats-tc0010.json`; `TC_REFSTATS=refstats-tc0010.json python score.py score <tag>` scores against it (written to `score-refstats-tc0010.json`). Python: `/data/stw/.venv/bin/python`. The render is a 2D orthographic capsule rasterizer in f64 on tree-local coordinates (integer micrometres minus the stem base), with no ray-cylinder test; the f32 cancellation S12 found in its ray tracer does not apply (the only f32 is the colour depth buffer, which the scored coverage image does not use).
- `conifer-eval nbprofile [--spacing-mm S] [--n 1 --address A]`: every 10 years, each stand member's foliage (the deposit rule), crown radius by three definitions, foliage by height decile and by radius; ground truth for captured neighbours. `compare` takes `--capture out` (crown-outline radius) and `--address A`.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-trees). Decisions proposed: one species model, three uses (growth simulation for promoted trees, offline archetype library grown by it, base generator instancing the library to ecology's targets); per-band chain crown proxy, cluster DAG with spray volumes, shoot volumes, explicit needles inside about 25 m, needle and bark lattices handed to `micro-plant`; budget 1.0 ms at the worst point. Spike S5b defines `arch_score` and `silhouette_score` and starts the realism climb. Follow-up tasks `trees-conifer-0002` to `0008`.
- 2026-12-10: S5b climb, 8 attempts (claude-agent-trees). Realism score 63.1 to 66.0 on tune photos, 65.5 to 64.1 held out (2 photos). Kept: 14-year needle retention (puts leaf area per DBH^2 inside Kaufmann et al. 1982). Reverted: explicit needles, persistent dead wood, reiteration, weather, leader damage, denser bud break. The main deficit is crown density: gap fraction is 0.6 in every variant, against 0.28 to 0.42 in photos, because the light model sheds any added interior foliage. Dead wood, weather and damage need their own published targets before the score can judge them.
- 2026-12-11: S5c crown density (claude-agent-s5c). Gap fraction 0.63 / 0.63 / 0.60 to 0.29 / 0.40 / 0.50 (photos about 0.25 / 0.35 / 0.41); held-out realism score 65.7 to 75.9 on 6 photos (was 2). Shedding was not the cause; shaded buds got no vigour. Kept: saturating bud light response, foliage light in the branch balance, STAR shoot widths. New deficit: pipe-model DBH too large for height (height/FVS 0.62). See spikes/s5c-crown-density.
- 2026-12-11: trees-conifer-0002, `growth@2` (claude-agent-trees2). Ported the S5c final growth table into the crate as `growth@2` with `break-limb` and `remove`, golden fixture, evaluation port. Port exact: the crate reproduces S5c's 4 tree hashes and score (76.26 / 75.89). Climb (15 attempts, `experiments.jsonl`): kept up to 4 internodal branches per leader shoot, upper-third gap 0.50 to 0.47, score 76.3 / 75.9 to 77.2 / 78.1 (seed set 2: 76.4 / 77.1 to 77.6 / 78.1). The trunk was not fixed: with this crown's leaf area, no DBH at 12.3 m satisfies both FVS height-diameter (needs DBH <= 27 cm) and Kaufmann et al. 1982 leaf area per DBH^2 (needs >= 35 cm). Raising height (leader x1.15) plus sapwood from foliage (LA:SA 0.28) puts every architecture metric in range but one (height/FVS 0.747, A 99.8), yet longer annual shoots spread the whorls and the crown opens (S 72.6 to 63.4, held out -4.0). A lead decision is needed (journal 2026-12-11). Cold replay 1.06 s CPU on a loaded machine, criterion <= 1 s not verified.
- 2026-12-11: trees-conifer-0009, `growth@3` (claude-agent-trees3). Step 1, sources: AF sun shoots carry 20.2 needles/cm and 0.0334 m^2 of one-sided needle area per m of shoot (Sanchez, Hughes and Smith 2016; Brodersen et al. 2006 agree at 0.034); KET82 full text read: AF total needle area = 0.437 x basal area, total/projected 3.21 on unflattened needles; KT81 LA:SA AF 1.88 m^2 per cm^2 of sapwood (abstract values, tables not retrieved). The 0.05 m^2/m in the leaf-area check was 50% high; the render's 0.0336 was right. Remeasured with 0.0334, growth@2's trunk is too thick on both checks (TLA/DBH^2 0.18, range 0.24 to 0.45; height/FVS 0.62): the conflict was an artefact of the unsourced number. Step 2: growth@3 sizes stems from foliage at KET82's basal-area ratio: DBH 44 to 38.5 cm, TLA/DBH^2 0.245, height/FVS 0.65, A 90.2 to 95.6; score 75.4 / 76.2 to 76.9 / 77.6 (seed set 2: 75.7 / 76.2 to 77.5 / 77.4). Still below growth@2's old 78.1 held out, which was scored with the 0.05 leaf area. Reverted: light model at 0.0334 (held out +2.3 and +1.4 on both seed sets but tune -1.1 and -2.0), 0.6 mm shoot floor (A 98.5, S -3.4), leader x1.15 (A 98.9, held out -3.6). Height/FVS stays out of range: the tree is short for its foliage, not too thick. Step 3: neighbour foliage 306 to 918 (above). 9 lines in `experiments.jsonl` (tags d00 to d04, m00 to m02, k01).
