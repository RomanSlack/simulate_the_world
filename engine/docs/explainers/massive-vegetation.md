---
title: "Millions of trees, billions of blades"
subtitle: "How Simulate the World plans to draw massive vegetation at 100 FPS, and where it stands on 2026-12-11"
---

*Written for the owner by claude-agent-explainer, 2026-12-11. Plain language first, numbers second. Every number comes from a file in this repo; the file is named next to it. "Computed" means worked out for this explainer from stated assumptions (script: `docs/explainers/tools/counts.py`). Results from spikes that are still running (S12b, S13b, S14b) are marked **in progress** and may change.*

# The short version

**The problem.** From 10 miles up, a Wasatch forest puts hundreds of millions of trees in front of the camera, each with about a million needles. Standing in a meadow, you look at billions of grass blades. The screen has about 2 million pixels and we get 10 milliseconds per frame. Drawing everything is impossible by a factor of millions (section 1).

**The strategy, in five ideas.**

1. **Store nothing, compute everything from an address.** Every plant is a pure function of an integer address on the planet, so the same tree appears on every visit and on every machine, and no list of trees exists anywhere. Special trees can be *grown* by a real growth simulation and remembered as about 1 KB of instructions (section 2).
2. **Spend detail only where pixels can see it.** Each kind of vegetation has a ladder of representations: every needle up close, fewer and wider needles a bit farther, a soft volume per tree farther still, and finally a "forest material" painted onto the ground. Each rung takes over roughly where the finer one stops being visible (section 3).
3. **Every rung must give the same light.** A forest at 10 km must have exactly the brightness and colour of the trees it stands for. That is harder than averaging colours, because gaps, shadows and the bright "hotspot" opposite the sun all depend on direction. Every rung is checked against a brute-force render of every needle (section 4).
4. **Trees are grown, not drawn.** Tree shapes come from a year-by-year growth simulation scored against published botany and against held-out photos it never trained on (section 5).
5. **Light is split by distance.** Mountains shadow with precomputed horizon angles, trees with shadow maps, grass with short screen-space rays, and anything smaller than a pixel through statistics carried by the material itself. Each shadow is counted exactly once (section 6).

**Where we stand.** The *representations* work: in all three spikes (forest S12, meadow S13, shrubland S14) most rungs match brute force within a few percent, and the far fields are cheap (0.17 to 0.76 ms). The *costs* and some *handoffs* do not work yet: the spike renderers are 1.3x (meadow, best case) to about 40x (forest) over budget in the middle and near distances, and several rung-to-rung steps are visible. Each gap has a measured cause and a next step (section 9). Nothing here runs in the engine yet; these are spikes, deliberately throwaway experiments.

| | Far (km away) | Middle (100 m to 1 km) | Near (under 100 m) |
|---|---|---|---|
| Forest (S12, S12b) | accurate and cheap (0.17 ms) | too bright, now fixed for side light in S12b; cost far over | accurate; cost far over; pops |
| Meadow (S13, S13b) | accurate and cheap (0.76 ms) | cost now fits to 300 m (S13b) | 1.3x to 2.5x over; visible handoff; flicker |
| Shrubland (S14, S14b) | accurate for sagebrush, cheap (0.45 ms) | missing hotspot, being fixed (S14b) | accurate; cost far over (software tracer) |
| Tree shapes (growth@4) | | | botany checks 100/100; photos 75.6 to 77.3 of 80 target |

# 1. The problem in numbers

**How much is in view.** Take the bench camera (1920 x 1080 pixels, 60 degree vertical field of view, looking 40 degrees down, as in spike S12) over flat subalpine forest at 1,248 stems per hectare (S12's stand; `layers/ecology/README.md` gives about 500 to 2,000 per hectare for subalpine stands, as an unverified order of magnitude):

| Camera distance | Ground in view | Trees in view | Trees per pixel (image centre) |
|---|---|---|---|
| 16 km (10 miles) | 3,405 km² | **425 million** | 57 |
| 4 km | 213 km² | 27 million | 3.5 |
| 1 km | 13 km² | 1.7 million | 0.22 |
| 200 m | 0.53 km² | 66,000 | 0.009 |
| 30 m | 0.012 km² | 1,500 | tiny |

*Computed (`docs/explainers/tools/counts.py`): flat ground, no curvature, whole view forested.*

Standing in a meadow with eyes 1.7 m above the ground and looking slightly down, at S13's 3,200 blades per m² (`spikes/s13-meadow/README.md`): **2.3 million blades** lie within 30 m, **217 million** within 300 m and **8.3 billion** within 2 km. *Computed, same script.*

**Why drawing them all cannot work.**

- A grown 80-year subalpine fir has 1.0 to 1.6 million needles (S12's nine trees, `spikes/s12-forest/README.md`). 425 million trees times 1.3 million needles is about 5.5 x 10^14^ needles. At the fastest triangle rate we have measured on the reference GPU (10.4 million triangles in 0.72 ms, spike S1b, `journal/2026-12-10.md`) and two triangles per needle, one frame would take about **21 hours** instead of 10 ms. *Computed.*
- Storing them is just as hopeless: at 0.59 MB per compressed grown tree (spike S5, `spikes/s5-tree-growth/README.md`) the trees in one 16 km view would need about **250 terabytes**. *Computed.*
- The meadow: S13 rasterized 2.6 million blades in about 5 ms (`spikes/s13-meadow/README.md`). The 8.3 billion blades within 2 km would take about **16 seconds** per frame at that rate. *Computed.*

**The way out.** At 16 km, 57 trees share one pixel. The pixel cannot show 57 trees; it can only show their *combined* colour. So the job is never "draw all the trees". It is "compute, for each of the 2 million pixels, exactly the light that the plants inside it would send to the camera", using the cheapest representation that gets that light right (`README.md`, "Why this is possible").

# 2. Nothing is stored: every plant is a function of its address

**The idea.** The planet is divided into a tree of cells: 6 cube faces, each split into 4, then 4 again, down to level 32 (`docs/ARCHITECTURE.md` section 4, ADR 0006). Every cell has an integer address. To decide whether a tree stands in a cell, the engine hashes the address with a seed and compares the result with the local tree density. Same address, same answer, every time, on every machine. Nothing is saved: the forest is *recomputed* whenever the camera needs it, and it is always the same forest.

**Who decides what** (ADR 0012, accepted 2026-12-11):

- **procgen-core** owns the mechanism: the hash (`seed4`), the integer coin flip (`survives_q`), jittered candidate positions, and a frozen table of layer numbers (ADR 0015).
- **ecology** decides every individual plant: which plant community grows here (from measured Earth data: LANDFIRE pre-settlement vegetation, soils, terrain, climate), how dense, which species, how old. It places plants in growth-form classes: trees on 2.2 m cells (level 22, up to 8,300 per hectare), shrubs on 0.55 m cells (level 24), bunchgrass clumps and forbs on 0.14 m cells (level 26), clonal groves such as Gambel oak and aspen on 35 m cells (level 18) (`layers/ecology/README.md`, ADR 0012).
- **Plant layers** (trees-conifer, grass, shrubs, ...) only draw: they take each placed plant and build its geometry. Grass blades are the exception: there are too many to place one by one, so the grass layer places them itself from ecology's density fields.

**Why the split matters.** If trees and shrubs each placed themselves at 30% cover, they would overlap and give 51% total cover instead of 60% (ADR 0012). A single placer also lets a shrub avoid growing inside a tree trunk.

**Discrete decisions are bit-identical.** "Does a tree exist here, which species" must never differ between CPU and GPU, or the same spot would show different trees on different machines. Measured: **0 mismatches** between CPU and GPU over 10 million cell keys and over 4.1 million placement candidates, on the RTX 4070 SUPER and on a software GPU driver (`layers/procgen-core/README.md`, metrics `hash_cpu_gpu_mismatch` and `placement_cpu_gpu_mismatch`). Continuous values such as positions may differ by a tolerance too small to see.

**Far views use the same plants.** From 10 km a cell holding 4,500 or more trees is described by its expected cover; finer cells sum the trees actually placed, so a cell whose few trees happen to be large is darker from 5 km too, and nothing jumps when individual trees appear (`layers/ecology/README.md`, "Statistics flow", rule 4).

## The Two Trees: real grown trees, remembered as instructions

Most trees are "recipe" trees: picked from a library of pre-grown archetypes and fitted to the size ecology asks for (planned: 5 species x 3 sites x 3 competition classes x 8 ages x 32 variants = 11,520 archetypes, at most 3 GB; not built yet, `layers/trees-conifer/README.md`). A tree that matters (a bookmark, an edit, the Two Trees showcase) is instead **grown**: a deterministic simulation runs it year by year from its seed and site.

The world remembers only the *instructions*, never the geometry (ADR 0007, `layers/world-state/README.md`): "grow this fir at this address for 80 years, with these neighbours". That instruction is **868 bytes** (open grown) or **1,004 bytes** (with 3 neighbours); replay rebuilds the same tree bit for bit on 1, 2, 7 or 16 threads, in about 0.46 to 0.69 s of CPU per tree. The whole Two Trees world is 3.7 KB (`journal/2026-12-11.md`). The S5 event is about 7,500 times smaller than the compressed tree it reproduces (`spikes/s5-tree-growth/README.md`).

![The Two Trees: two subalpine firs on real Wasatch sites (Twin Peaks west flank, 2,952 m, 80 years; near Lake Mary, 2,893 m, 65 years), rebuilt from a 2-event log. Diagnostic line render, not a final render. Source: `gallery/2026-12-10/290-world-state-two-trees.png`.](img/two-trees.png){width=50%}

**Limit, honestly:** a whole forest of individually grown trees does not stream yet. Subalpine forest holds 5 x 10^4^ to 2 x 10^5^ stems per km², 70 to 270 times what the replay cache can serve at flight speed (`layers/world-state/README.md`). That is why the base world uses the archetype library and only special trees are grown individually.

# 3. Detail follows pixels: the level-of-detail ladder

**The idea.** A needle is 25 mm long; at 1080p it shrinks to one pixel at about 23 m. A whole 14 m fir shrinks to one pixel at about 13 km. A 3 mm grass blade becomes one pixel wide at 2.8 m; a 1 m sagebrush becomes one pixel at 935 m (`layers/trees-conifer/README.md`, `layers/ecology/README.md`, computed there). Beyond those distances, drawing the parts wastes time and causes shimmer, because many parts land in one pixel. So each vegetation type gets a **ladder** of representations, each one derived by measurement from the rung below it:

![The ladders as built in the three spikes and as planned in the conifer layer spec. Switch distances are for the 1080p camera; in S13 the far blade switch depends on view angle (about 65 to 136 m at a 20 degree view); the short first meadow segment is the S8 "hero blade" (below 4 cm). Sources: `spikes/s12-forest/README.md`, S12b experiment b09 (in progress), `layers/trees-conifer/README.md`, `spikes/s13-meadow/README.md`, `spikes/s14-shrubland/README.md`.](img/lod-ladder.png)

**The rungs in plain words.**

| Rung | What it is | Forest (S12) | Meadow (S13) | Shrubland (S14) |
|---|---|---|---|---|
| Full geometry | every needle, blade or leaf as a real surface | G0, within 1.3 m | E0, every blade, within about 3.4 m | L0, every leaf, within 9.2 m |
| Pruned | keep a hash-chosen subset, make survivors wider so the total leaf area stays the same (Cook et al. 2007) | G1 (1/4 of needles) and G2 (1/16), to 21 m | E0 thinned, 7 nested levels, to about 65 to 136 m | L1, to 112 m |
| Aggregate | no individual parts; a soft volume or layer with measured density, gaps and shading | V: a voxel volume per tree, 6 levels of detail | E1: an 8-layer "turbid canopy" material | L2: a soft ellipsoid per crown |
| Far material | a reflectance function painted on the ground, baked from renders of the full geometry | F, beyond 2.5 to 4 km (S12b: from 1 km) | (ecology's far-field material; not built in S13) | L3, beyond 877 m |

::: floatfig
![S12 forest ladder, path-traced reference over every needle (left) against the engine ladder (right), sun 60 degrees high, from 16 km down to 0.3 m. Mean brightness error: +2% at 16 km, +14% at 4 km, +25% at 1 km, -4% at 200 m, +5% at 30 m, -2% at 3 m, +3% at 0.3 m. The bright haze at 4 km and 1 km is the "stand too open" error of section 4. Source: `gallery/2026-12-10/392-s12-ladder-side60.jpg`.](img/s12-ladder.jpg)
:::

**Rules every ladder follows** (ADR 0010, Proposed):

- **Handoffs by hash, one plant at a time.** Each plant switches rung at its own hashed distance, so a band of trees changes gradually rather than all at once, and a plant is never drawn twice at full weight.
- **No memory of the past.** Which rung is drawn depends only on where the camera is now. Fly the Dive backwards and you see exactly the same frames (`dive-grass-to-orbit`).
- **Derived, never tuned.** Every rung is computed from the rung below, and fitted only against brute-force renders of that finer rung, never adjusted by eye or to satellite photos.

**How handoffs are checked.** Each spike renders the same view twice: once with its ladder, once by brute force (every needle, blade or leaf, path traced with many samples per pixel). The mean brightness error must stay within 3% (8% at the worst direction), each handoff may change brightness by at most 0.5 of one 8-bit display level, and the total drift across the whole Dive at most 2 levels. A separate "pop" test (from spike S7) counts pixels that jump by more than 2 levels between consecutive frames; at most 1 in 10,000 may.


# 4. The far view must be "prefiltered": the same light at every distance

**Why averaging colours is not enough.** The obvious way to draw a far forest is to average the colour of its needles. That gives the wrong answer, for three measured reasons (ADR 0010, `docs/research/07-appearance-prefiltering.md`):

- **Shadows hide inside the average.** Small bumps cast small shadows. Remove the bumps and keep the average colour, and the surface gets brighter. Spike S7 measured terrain getting 3 levels brighter over 20 levels of detail with an unchanged average colour.
- **Gaps depend on direction.** Looking straight down into a fir stand (leaf area 6, typical clumping) you see the forest floor through 16.5% of it; at 75 degrees from vertical you see 0.1%. A far forest that does not know this has the wrong colour at every angle but one.
- **The hotspot.** When the sun is directly behind you, you see only sunlit surfaces: every shadow hides behind the thing that casts it. That is why a forest or a lawn glows around your own shadow seen from a plane. In a fir stand with the sun 60 degrees high, the sunlit ground visible at that point is **8 times** what independent gaps would give. Measured hotspots over forests are 1 to 5 degrees wide (Bréon et al. 2002), which is 16 to 80 pixels on our screen: clearly visible.

**What every rung must preserve instead** (ADR 0010): four quantities, each as a function of sun and view direction. In plain words: **R**, how bright the patch looks; **C**, how much of the ground it hides; **T**, how much sunlight gets through to the ground; and **J**, how much of the ground is both visible *and* sunlit (the hotspot lives in J). They are measured on *rendered* output, never on input parameters, and no rung may store baked sunlight (the sun moves with the time slider).

## What the spikes found

**Forest: the stand was too open at 1 to 4 km (S12), now fixed for side light (S12b, in progress).** Each tree's voxel volume was fitted so that the tree *alone* hides exactly as much as its needles do. Yet a whole stand of those volumes hid only 80% of the ground against 89% for real needles, so sunlit ground leaked through and the forest was 16 to 25% too bright at 1 km (`spikes/s12-forest/README.md`). The cause: matching each tree's average does not match *where inside the crown* the needles sit, and a simple volume of independent voxels cannot represent gaps that line up (Vicini et al. 2021 describe exactly this). S12b fits one correction per level and view angle against whole stands of needles: at 1 km side light the error went from **+21% to -0.2%**, at 4 km from +9% to -1.1%, and the leaked sunlit ground was halved; texture contrast dropped (0.83 to 0.75) and low sun is not yet re-measured (S12b experiment b03b). S12b also found that the far material F, used alone from 1 km, is already within 3% in 4 of 6 sun and distance cases (low sun -5%) (experiment b09).

**Shrubland: the aggregate crown had no hotspot (S14), now mostly fixed (S14b, in progress).** S14's near rungs match brute force within 0.3 levels and its far material passes for sagebrush (1.2% mean, 5.4% worst). But L2, the soft ellipsoid per crown, had no hotspot at all: Gambel oak's was 71 to 96% too weak, and the 50 m view was up to 11.9 levels too bright where L2 is drawn (`spikes/s14-shrubland/README.md`). S14b diagnosed two separate effects (S14b experiments e01 to e14):

- **Correlated gaps (the hotspot).** A sun ray and a view ray that pass close to each other go through the same gaps. S14b measured this correlation on real leaves (for sagebrush: 0.90 at 2 mm apart, 0.54 at 2.5 cm, 0.12 at 16 cm) and fed it into the shadow test (the Kuusk 1985 model). Oak hotspot brightness error went from **-42% to +7%/+10%**.
- **Clumping.** Leaves come in clumps that shade each other. Looking roughly toward the sun (125 degrees from the hotspot), only 24% of the visible sagebrush leaf surface is sunlit, while a smooth volume assumes about 70%. A measured clump correction brought sagebrush's mean error from **15.2% to 2.7%** and oak's from 13.9% to 8.9%; in the 50 m view, the L2 region went from +11.4 to +1.2 levels in side sun. Still open: with the sun behind the camera it now overshoots (-4.6 levels), oak forward scatter is 15 to 30% dark, and a bug in the far-material bake (grazing views baked over bare ground) explains the remaining 300 m error.

![S14 goniometer near the hotspot: brightness along the sun-view plane for oak (left) and sagebrush (right), four sun heights. Full leaves (L0, black), pruned leaves (L1, blue) and the far material baked from L0 (L3, green) all show the sharp hotspot peak at 0; the original soft-crown level (L2, red) is flat: no hotspot. S14b's fix is not in this chart. Source: `gallery/2026-12-10/410-s14-hotspot-by-level.png`.](img/s14-hotspot.png)

::: floatfig
![S13 meadow ladder: engine (left) against brute force through every blade (right), 10 km to 0.1 m, sun 45 degrees, low-resolution software run. Mean error -2.4% to +3.1% at every distance. The far rungs (10 km to 300 m) are the smooth E1 material, which is why they lack the speckle of the reference. Source: `gallery/2026-12-10/400-s13-ladder-a-cam-cpu-v2.jpg`.](img/s13-ladder.jpg)
:::

**Meadow: each rung is right, the seam between them is not (S13, S13b in progress).** Every rung is within about 3% of brute force from 10 km to 5 m, and the hotspot was measured from the blades themselves (correlation lengths 3 mm, about one blade width, and 90 mm, one tussock). But where blades (E0) hand over to the canopy material (E1), the two sit on opposite sides of the truth: blades 2 to 4% bright, canopy 4 to 9% dark. At 1080p the step is **-7.4 levels** at 50 m against a 0.5 gate (S13b experiment s13b-030). Doubling E1's layers recovers a quarter of it. A second, larger problem: E1 is smooth, while real grass and E0 have strong pixel-to-pixel texture (block variation 24.8 vs 0.7 levels), so the edge shows as a change of texture even where brightness matches. E1 needs a per-pixel variation term before it can move closer.


**Popping.** Forest handoffs pop: 5.6% of pixels jump more than 2 levels at worst, all between 3 and 100 m, because pruned needles vanish abruptly (gate 0.01%); beyond 100 m there is exactly zero popping (S12). Shrubland pops are below the per-frame sample noise everywhere (S14). Meadow blades pop on 12 to 17% of pixels between 300 m and 0.5 m, because slowly widening sub-pixel blades flip pixel samples; a smoother "coverage splat" halves it at 300 to 50 m but is far too slow as written (S13b experiments s13b-025, s13b-026).

# 5. Growth models make the trees botanically real

**The idea.** A recipe tree (draw a cone, stick on branches) never has the statistics of a real one: lower branches dying in shade, asymmetric crowns at a forest edge, dead wood. So conifers come from a light-driven growth simulation: each year every bud gets light from a shared light grid, light flows down the branches as "vigour" (Borchert and Honda 1984, Palubicki et al. 2009), shaded branches die, stems thicken by the pipe model (`spikes/s5-tree-growth/README.md`). It is deterministic and integer-based, so replay is exact.

**How we know it is right: two rulers.**

- **Botany (architecture score).** Measured quantities against published equations: height for a given trunk diameter (US Forest Service FVS Utah variant), crown width (Bechtold 2004), total needle area per trunk size (Kaufmann et al. 1982), crown ratio, branch angle.
- **Photos (silhouette score).** Side renders against licensed photos of real subalpine firs: crown outline, gap fraction in the lower, middle and upper thirds of the crown, edge roughness. Every third photo is **held out**: the climbing agent never sees its score while climbing, so a gain on held-out photos is a real gain and not fitting to the test (`spikes/s5b-conifer-realism/README.md`). Photos are evaluation only, never textures.

**Two lessons from the climb, both about checking the ruler.**

- **The needle-area ruler was 50% high.** The tree's leaf area had been computed with 0.05 m² of needles per metre of shoot, an unsourced number. Two independent field studies give **0.0334** (Sanchez et al. 2016; Brodersen et al. 2006). With the right number an apparent conflict between trunk size and crown disappeared (trees-conifer-0009, `journal/2026-12-11.md`).
- **The photo ruler drew shoots 1.6x too wide** (3.0 cm instead of the measured 1.87 cm), which made sparse crowns look dense and inflated scores: growth@3 fell from 77.6 to 69.4 held out on the corrected ruler (trees-conifer-0010).

**Where it stands.** growth@4 (trees-conifer-0011) scores **100 of 100** on botany (every check in range for the first time; 99.9 on a second seed set) and **75.6 and 77.3** on held-out photos for two seed sets, against a target of 80. Its crown gaps by third are 0.30 / 0.33 / 0.42 against 0.28 / 0.35 / 0.40 in the photos. The held-out photos still have a denser lower crown than the model (gap 0.22 vs 0.30). Open-licensed whole-crown photos are nearly exhausted (5,015 iNaturalist photos screened, one new usable crown), so more need field photos (task `trees-conifer-0012`).

![The same four 80-year subalpine firs grown by growth@3 (top: held-out photo score 69.4) and growth@4 (bottom: 75.6), on the corrected ruler. Source: `gallery/2026-12-11/640-trees-growth4-sheet.jpg`.](img/growth4-sheet.jpg)

**Not yet botanically covered:** krummholz at Twin Peaks (1 to 2 m wind-shaped mats where the Dive lands), Engelmann spruce, Douglas fir, limber and white pine parameters, junipers, branch sag under snow, and wind (`layers/trees-conifer/README.md`, open questions). Sagebrush and Gambel oak exist only inside S14, built from published sizes and spectra (`spikes/s14-shrubland/README.md`).

# 6. Light and shadows

**The idea: split each sun ray by distance** (`layers/lighting-gi/README.md`, Decision 1). A shadow only needs to be as sharp as its blur (penumbra) or one pixel, and the penumbra grows with the distance to whatever casts it. So:

| Shadow caster | Distance along the sun ray | Technique | Status |
|---|---|---|---|
| Mountains, ridges, the Earth's edge | far | **horizon pages**: for each terrain texel, the height of the horizon in 16 directions; works for any sun position at no extra cost, and also gives sky light | being built (`lighting-gi-0002`), not measured |
| Trees, boulders, cliffs | middle | **shadow maps** (cascades) rendered from the sun | S11 decided; cost not yet within budget |
| Grass blades, pebbles, a blade's own base | under 2 m | **contact shadows**: a short march in the depth image | spec |
| Anything smaller than a pixel | inside the pixel | **statistics in the material**: gap fractions, hotspot, baked far-field shading | per spike (section 4) |

Each caster is counted **once**: the lighting layer publishes, per pixel, the size above which it casts shadows, and below that size the material's own statistics take over (ADR 0010 point 3, ADR 0011). Without that rule a forest would be shadowed twice and look too dark.

**S11: ray tracing vs shadow maps** (`spikes/s11-shadows/README.md`, 2026-12-11). Ray-traced sun visibility was **4 to 8 times more accurate** and the tracing itself is cheap (0.49 ms at full resolution). But keeping the ray-tracing structures up to date for a world generated on the fly at 447 m/s costs **54 to 209 ms of CPU per frame** and 427 to 901 MB of memory through today's wgpu, which has no fast update path. Two shadow-map cascades cost 2.5 to 3.2 ms against a 0.80 ms budget; *cached, scrolling* cascades cost 0.36 to 0.50 ms when nothing has to be fully redrawn, and about 3 ms when it does. **Decision: cached, time-sliced shadow maps for now; grass never goes into any shadow structure** (it changed visibility by under 0.01, because dense grass shadows its own ground anyway). Ray tracing comes back when wgpu supports updating its structures on the GPU. Unproven: whether time-sliced redraws stay under 0.80 ms, and how caching survives trees swaying in wind.

![S11 at 228 m above ground: 256-ray reference (left), two-cascade shadow maps (second), ray query (third and fourth). The shadow maps lose most of the forest's shadow at this height: their near texel is 4.6 m, not the 2 m the spec assumed. Source: `gallery/2026-12-10/370-s11-sheet-f0150.jpg`.](img/s11-shadows.jpg)

**Canopy self-shadowing** (a tree shading itself and its neighbours) is the largest cost in the forest spike. S12 traces cones through the voxel volumes for sun and sky at every pixel, plus a short exact shadow ray for the last few centimetres (without it, full-geometry trees were 15.5% too bright). Those cone traces are **58 to 89% of S12's cost** (S12b experiment b00). S12b precomputes the visibility per voxel into a "light atlas" and runs 1.6 to 2.4x faster; up close the atlas was wrong (each tree's real neighbours differ from the average), so S12b keeps exact cones for anything nearer than 10 m. Grass in S13 uses a high-resolution shadow map within 3 m and statistics beyond. Also open: at 15 degrees sun a forest edge casts a 112 m shadow visible from 20 km while its trees are still a ground material (`layers/lighting-gi/README.md`, open question 3).

# 7. The camera and the eye

The engine has more than one observer (ADR 0013). The **camera** is the 1080p, 60 degree frame: one pixel covers 3.3 arcminutes (935 pixels per radian). The **eye** observer models foveal human vision: one pixel per arcminute (3,438 per radian), over a narrow field (9 degrees in S12, 18 in S13).

Because every ladder switches by *pixel footprint*, the eye needs 3.7x finer detail at the same distance, so it draws blades and needles 3.7x farther out. In S13 that means up to 9.1 million blades and 15.5 ms p99 (S13b's best: 6.97 ms) where the camera needs 2.6 million (`spikes/s13-meadow/README.md`, S13b s13b-028). S12's eye observer is within 2% of brute force at every distance it was run (16 km, 4 km, 1 km, 200 m), including 1 and 4 km where the camera fails. The bench scores the camera's displayed image; golden frames record which observer was used (ADR 0013).

# 8. The frame budget and what each band costs today

**The budget.** The whole frame is 10.0 ms at 1920 x 1080 on an RTX 4070 SUPER, at the 99th percentile (one frame in a hundred may be slower) across the entire Dive (AGENTS.md rule 5). Everything shares it: terrain, sky, clouds, water, shadows, upscaling. Vegetation's share as currently written down:

| Line | Budget (ms) | Where it is written |
|---|---|---|
| ecology placement (all plants) | 0.25 | `layers/ecology/README.md` |
| ecology far-field material | 0.30 | same |
| conifers (generation 0.30, drawing 0.45, shading 0.25) | 1.0 | `layers/trees-conifer/README.md` |
| grass | 2.0 | proposed by S13 only |
| shrubs | 1.0 | assumed by S14 only |
| sun shadows (shared by everything) | 0.80 | ADR 0011 |
| **vegetation total** | **4.55** (plus its share of shadows) | not agreed: no vegetation lines in any accepted budget yet |

**Measured cost per distance** (GPU, 1080p, reference GPU, exclusive lock, only frames at full clock; the machine was shared with many agents, so numbers are upper bounds). The spikes use **software ray tracers or test renderers, not the engine's rasterizer**, so near-field numbers are upper bounds on method cost, not engine numbers:

![GPU time per frame against distance for each mass, with the vegetation slice (dashed) and the whole 10 ms frame (dotted). Log scales. Sources: `spikes/s12-forest/README.md`, S12b experiment b04 (medians, approximate clocks, in progress), `spikes/s13-meadow/README.md`, S13b README (in progress), `spikes/s14-shrubland/README.md`.](img/cost-vs-budget.png)

| Forest, ms p99 | 16 km | 4 km | 1 km | 200 m | 30 m | 3 m | 0.3 m |
|---|---|---|---|---|---|---|---|
| S12 | **0.17** | 139 | 206 | 353 | 407 | 144 | 104 |
| S12b, median, in progress | | 11.3 | 50.9 | 104 | 269 | 77 | 44 |
| budget | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 |

| Meadow, camera, ms p99 | 10 to 2 km | 2 km to 300 m | 300 to 50 m | 50 to 5 m | 5 to 0.5 m | 0.5 to 0.1 m |
|---|---|---|---|---|---|---|
| S13 | **0.76** | 3.29 | 7.01 | 8.13 | 7.35 | 3.60 |
| S13b best (compute raster, 2 px blades), in progress | **0.76** | **1.50** | 2.88 | 4.83 | 4.93 | 2.56 |
| budget (proposed) | 2.0 | 2.0 | 2.0 | 2.0 | 2.0 | 2.0 |

| Shrubland, ms p99 | 10 km | 2 km | 300 m | 50 m | 5 m | 0.3 m |
|---|---|---|---|---|---|---|
| S14, visibility only | **0.45** | 1.83 | 5.72 | 20.1 | 30.8 | 11.5 |
| S14, with sun shadow rays | **0.45** | 7.26 | 10.2 | 37.2 | 54.2 | 21.2 |
| budget (proposed) | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 |

Bold = within budget. Reading the tables: **the far field is solved on cost** for all three masses (0.17 to 0.76 ms). The meadow now fits out to 300 m and is 1.3 to 2.5x over nearer in. Forest and shrubland are far over in the middle and near bands, mostly because the spikes trace rays in software through volumes and leaves; the engine plan is to rasterize those levels.

![S14 shrubland approach (engine ladder, side sun): 10 km, 2 km and 300 m on top; 50 m, 5 m and 0.3 m below. Gambel oak clones are the dark green discs. Source: `gallery/2026-12-10/410-s14-approach-sage-side.jpg`.](img/s14-approach.jpg)

# 9. What is proven, what is not, and the plan for each gap

**Proven (measured, at least in a spike):**

- Deterministic placement and identity: 0 CPU/GPU mismatches on 10^7^ keys and 4.1 million candidates; the same plant on every visit.
- Grown trees stored as about 1 KB events and replayed bit-exactly (Two Trees).
- Every level of every ladder is *derived* by measurement from the level below, with no hand-tuned constants, and most levels land within a few percent of brute force.
- The far field for all three masses: within about 5% of brute force (forest material from 1 km, S12b; meadow E1; sagebrush L3) at 0.17 to 0.76 ms.
- The hotspot can be measured from the real geometry and carried by an aggregate (S13's two-scale fit; S14b's correlated-gap model).
- Tree architecture inside every published range (growth@4).
- Shadows: the trade-off between ray tracing and shadow maps on this stack is measured, not guessed.

**Not yet, with the plan:**

| Gap | Measured | Cause | Next step |
|---|---|---|---|
| Forest cost, 4 km to 0.3 m | 104 to 407 ms p99 (S12), 11 to 269 ms median so far (S12b) | software ray tracing; cone-traced self-shadowing 58 to 89% | S12b: light atlas, stand material from 1 km; then rasterized geometry levels through render-core's cluster pipeline (S1b's compute rasterizer for sub-pixel needles); hardware ray tracing later |
| Forest brightness, 1 to 4 km | +16 to +25% (S12) | stand of per-tree volumes too open | stand-level fit: fixed for side sun in S12b (-0.2%); low sun and texture contrast still open; non-exponential transmittance as the principled fix |
| Forest pops, 3 to 100 m | 5.6% of pixels vs 0.01% | needles cut off abruptly | per-needle fade windows (built in S12b, not measured yet) |
| Forest V to F handoff | linear blend of two full representations | breaks ADR 0010 rule 5 | per-tree hashed handoff |
| Meadow cost, 300 m to 0.1 m | 1.3 to 2.5x over 2.0 ms (S13b) | rasterizing 0.8 to 1.3 million strips, their shading, a 0.8 to 0.9 ms shadow map | faster coverage splat in workgroup memory; earlier E1 once E1 has texture; explain the shadow-map cost |
| Meadow handoff | -7.4 levels at 1080p | E1 too dark at grazing angles; no texture in E1 | 16 layers (recovers a quarter); per-pixel variance term in E1 |
| Meadow flicker | 12 to 17% of pixels | sub-pixel blades widening | analytic coverage (halves it at 300 to 50 m); needs a fast version |
| Shrub L2 hotspot and clumps | oak hotspot -71 to -96% (S14) | smooth volume has no gap correlation or clumping | S14b: Kuusk correlated gaps + clump correction (oak hotspot now +7 to +10%); hot-sun overshoot and oak forward scatter remain |
| Shrub cost | 6 to 31x over 1 ms inside 300 m | software tracer | engine rasterizer path (not yet measured) |
| Sun shadows | 2.5 to 3.2 ms vs 0.80 | redrawing cascades | cached, time-sliced cascades; near cascade fitted to visible depths |
| Tree realism on photos | 75.6 to 77.3 vs 80 | lower crown too open; few photos | lower-crown work; owner's field photos (`trees-conifer-0012`) |
| Wind | not in any tree or shrub spike | | ADR 0010 requires one wind function for all levels; cached shadows must survive sway |
| Real scenes | spikes use flat ground, one community, uniform sky, no atmosphere | | first engine integration on Wasatch terrain |

**Honesty notes.** All spike timings were taken on a reference machine shared by many agents (load average often 30 to 70, desktop with four monitors in use); only frames at full GPU clock were kept, but numbers are upper bounds and some runs varied by about 50% (S14). In-progress results (S12b, S13b, S14b) are snapshots of experiment logs, not final READMEs.

# 10. Where the documents disagree (and open decisions)

Found while writing this; none blocks the spikes, but each will confuse the next reader.

*Update (later 2026-12-11, branch `docs/vegetation-budget-and-consistency`):* items 1, 2, 5, 7 and 8 are fixed in the documents named (ecology README, ARCHITECTURE section 6, lighting-gi Decision 1, journal correction note, a 4 m stand-grown crown in both specs). Items 3, 6 and 9 are answered by ADR 0010 Amendment 1 (stand material from about 1 km; pop gate 1e-4 on resolved frames), item 4 by ADR 0017 (Proposed). The text below is kept as written on 2026-12-11.

1. **Plant classes.** ADR 0012 (accepted) says ecology places plants by *growth form* and needs no `survives_q32`; `layers/ecology/README.md` still defines classes by *current height* ("trees and saplings above 1.4 m") and asks for `survives_q32` and Q16 densities.
2. **Frame order.** ADR 0011 (accepted) puts light inputs *before* material shading and says ARCHITECTURE section 6 must change; `docs/ARCHITECTURE.md` section 6 still lists lighting after material resolve, and still says S1b "is testing" GPU selection (done).
3. **What draws a tree at 1 to 10 km.** ARCHITECTURE section 3 says "impostors or voxel aggregates"; ADR 0010 rules out impostors with baked light; the conifer spec plans an analytic crown proxy (1.5 to 10 km) and explicit needles out to 25 m; S12 used voxels to 2.5 to 4 km and full needles only within 1.3 m; S12b moves the stand material in to 1 km. No document reconciles these yet.
4. **Vegetation budget.** The conifer spec leaves 0.95 ms of generation for *all* plant layers and takes 1.0 ms for conifers; S13 assumed a 2.0 ms grass slice and S14 a 1.0 ms shrub slice on their own. Together with ecology that is 4.55 ms of a 10 ms frame, and no accepted budget file contains vegetation lines (trees-conifer open question 6).
5. **Shadow cascade size.** lighting-gi Decision 1 still assumes a near-cascade texel of 0.009 x height and a 0.80 ms sun line; S11 measured 0.020 x height and 2.5 to 3.2 ms (the README notes this but the decision text is not amended).
6. **ADR 0010 is still Proposed**, while every vegetation spike gates on it and accepted ADR 0012 relies on it.
7. **Tree realism headline.** The morning summary in `journal/2026-12-11.md` reports held-out realism "65.7 to 78.1"; that was scored with the too-wide shoot ruler. On the corrected ruler growth@3 is 69.4 and growth@4 75.6 to 77.3.
8. **Crown size for "1 pixel" distances.** The ecology spec uses a 6.6 m crown (1 px at 6.2 km), the conifer spec a 4 m crown (1 px at 3.7 km).
9. **Pop gate.** ADR 0010 and S7 allow at most 1 pixel in 10,000 (1e-4) above 2 levels; the S13b README tables state the gate as 2% of pixels.

# Glossary

**8-bit level:** one step of 255 in displayed brightness; about the smallest change a careful viewer notices in a large flat area. **Brute force / reference:** a slow render of every needle, blade or leaf, used as ground truth. **Hotspot:** the bright patch opposite the sun where all shadows are hidden. **Gap fraction:** the share of view (or sun) rays that pass through vegetation to the ground. **LOD (level of detail):** one rung of a ladder. **p99:** the time that 99 of 100 frames beat. **Prefiltering:** building a coarse representation that reproduces the light of the fine one, not just its average colour. **Spike:** a throwaway experiment that answers one question with measurements. **Held out:** evaluation data never used while tuning.

# Sources

Decisions: `docs/decisions/0010-appearance-prefiltering-contract.md`, `0011-lighting-frame-order-and-light-inputs.md`, `0012-plant-placement-ownership.md`, `0013-observer-contract-and-rod-channel.md`, `0015-layer-id-table.md`, `0016-atmosphere-ground-albedo-per-frame.md`. Architecture and research: `README.md`, `docs/ARCHITECTURE.md`, `LAYERS.md`, `docs/research/07-appearance-prefiltering.md`. Spikes: `spikes/s1b-gpu-selection`, `s5-tree-growth`, `s5b-conifer-realism`, `s5c-crown-density`, `s8b-blade-realism`, `s10-ground-surface`, `s11-shadows`, `s12-forest`, `s13-meadow`, `s14-shrubland` (README and `experiments.jsonl` each). In progress, read from agent worktrees on 2026-12-11: S12b (`spikes/s12b-forest`, experiments b00 to b10), S13b (`spikes/s13b-meadow`, s13b-001 to s13b-034), S14b (`spikes/s14-shrubland/experiments.jsonl` on branch `spikes/s14b-shrub`, e00 to e17). Layers: `layers/trees-conifer`, `ecology`, `lighting-gi`, `procgen-core`, `world-state` (README each). Journal: `journal/2026-12-10.md`, `journal/2026-12-11.md`. Figures: our own gallery renders and charts only (`gallery/2026-12-10`, `gallery/2026-12-11`); the two diagrams are generated by `docs/explainers/tools/make_figures.py`.
