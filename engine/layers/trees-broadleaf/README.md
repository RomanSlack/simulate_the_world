# Layer: Broadleaf trees (`trees-broadleaf`)

**Maturity:** M1 (Specced; a first live version runs behind `--trees`)
**Bands:** B3 to B5 (about 3 km to 10 cm)
**Depends on:** `ecology` (community field, placement contract, ADR 0012), `procgen-core` (placement lattice, seeds), `planet-shape`, `terrain` (ground height), `render-core` (frame graph, `vis.depth`), `lighting-gi` (`light.sun_vis`), app material resolve
**Depended on by:** `trees-conifer` and `shrubs` (they draw into the shared tree frame, Outputs), `flowers` (reads `trees_broadleaf.surface`), `ecology` (realized crown aggregates, later), `lighting-gi` (casters, later), `grass` and `shrubs` (stem exclusion, later)

## Purpose

Deciduous broadleaf trees as individual plants: Fremont and narrowleaf cottonwood, box elder and peachleaf willow in lowland riparian corridors, and Gambel oak stems, wherever ecology's community field puts them. Their form, leaves, bark and light. Not responsible for where trees stand or which species (that is `ecology`, ADR 0012), conifers (`trees-conifer`), shrub-form willows and coyote willow thickets (`shrubs`), or the far-field canopy colour seen from tens of km (ecology's material bake).

## What reality looks like

| | Fremont cottonwood | Narrowleaf cottonwood | Box elder | Peachleaf willow | Gambel oak (Wasatch) |
|---|---|---|---|---|---|
| Height | 12 to 25 m | 10 to 18 m | 8 to 15 m | 6 to 12 m | 2 to 5 m in thickets (to 10 in ravines) |
| Crown | broad, open, flat topped, width about height | narrow, ascending branches, width about half the height | broad, irregular, rounded | irregular rounded, drooping twigs | clonal mottes: dense, foliage from near the ground, open grass between clumps |
| Stem | one short massive trunk forking low into 2 to 4 limbs | single, slender | short, often divided near the ground | 1 to 4 leaning stems | many crooked ramets from one root system |
| Leaf | deltoid, coarse teeth, 5 to 7 cm, bright yellow-green, glossy | lanceolate 5 to 10 x 1 to 2.5 cm | pinnate, 3 to 7 ovate leaflets | lanceolate 5 to 12 cm, pale below | deeply lobed 7 to 15 cm, dark glossy |
| Bark | thick, deep furrows, grey | smooth grey-green, furrowed at the base | light grey-brown, shallow furrows | brown-grey, furrowed | grey, rough, scaly |

Sources: USDA Silvics of North America vol. 2 (Burns and Honkala 1990), USDA PLANTS fact sheets. Wasatch Front valley trees sit in the lower half of the ranges (semi-arid, about 400 mm precipitation).

- **Corridors.** Lowland riparian woodland along the Jordan and the canyon creeks (Mill Creek about 1 km south of the standpoint): linear green corridors 50 to 500 m wide (ecology README). LANDFIRE maps them as Inter-Mountain Basins Montane Riparian Systems, 1 to 3 pixels (30 to 90 m) wide near the standpoint.
- **Leaf optics** at the render channels 630 / 550 / 445 nm: reflectance about 0.05 / 0.12 / 0.04, transmittance about 0.04 / 0.10 / 0.02 (LOPEX93, PROSPECT-5 at chlorophyll 35 to 50 ug cm^-2). Backlit leaves glow yellow-green: transmitted green is close to reflected green.
- **Crown structure.** Leaf area index of isolated deciduous crowns 2 to 4 (on crown projected area). Leaves are clumped on shoots (clumping index about 0.6 to 0.8), so crowns have holes at every scale.

## Representation per scale band

| Band | Representation | Source | Handoff |
|---|---|---|---|
| B3 (3 km to 300 m) | LOD2 archetype: trunk and scaffold tubes, 1 in 10 leaf cards at sqrt(10) the edge, card alpha prefiltered to a round clump of the same mean | procedural (grow.rs), placement from ecology | instance appears once the tree is 1 px tall; far field below that is terrain's measured albedo (to be ecology's bake) |
| B4 (300 m to 20 m) | LOD1: branches over 5 cm, 1 in 3 cards at sqrt(3) the edge | procedural | LOD switch by tree height on screen: 70 px |
| B5 (20 m to 0.1 m) | LOD0: branches over 12 mm, every card, every leaf drawn analytically on the card (shape, midrib, per-leaf tilt and colour) | procedural | 350 px |

LOD switches keep the crown's leaf area (cards x area constant), so a crown's mean cover does not jump; individual cards do pop (stage 2: dithered cross-fade).

## Inputs

- `ecology`: `CommunityField` (state and cover pages), community table (tree cover per community). Species weights within riparian communities are a PLACEHOLDER here (`species.rs`) until ecology publishes them (ecology-0006).
- `procgen-core`: `PlacementSpec`, `candidates`, `survives_q`, `LayerSeed`.
- `terrain`: CPU `height_at(lat, lon, 22)` for tree bases (through the app, as a closure).
- Per frame from the app: camera, camera-relative view-projection, sun direction, terrain's direct and sky weights (`TreeFrameInput`).

## Outputs (contract)

- `trees_broadleaf.draw` writes `vis.depth` (loaded, depth test Greater, reversed Z) where trees are, so every later pass sees them.
- `trees_broadleaf.surface` (Rgba16Float, render size): rgb = shade in the material resolve's units (albedo x (S direct + K sky)), a = 1 + the share of the shade that is direct sun (0 where no tree). The resolve multiplies the direct share by `light.sun_vis`. This stands in for `vis.buffer` plus a material id until the material system (ADR 0018) resolves vegetation.
- Placement CPU reference `place::place` (ecology owns the contract; this is its tree class restricted to broadleaf communities, PLACEHOLDER constants listed in `place.rs`).

**The shared tree frame** (proposed [ADR 0310](../../docs/decisions/0310-near-plants-share-one-tree-frame.md)). Three layers draw into it: this one, `trees-conifer` (`stand/src/shoots.rs`, ADR 0106) and `shrubs` (`src/near.rs`, ADR 0095). `flowers` and the app's resolve read `SURFACE`; only the resolve reads `SUN_DEPTH`. Changing any item below needs the owners of `trees-conifer` and `shrubs`.

- `SURFACE` and `SURFACE_FORMAT`: id and format of `trees_broadleaf.surface`, units as above. This layer creates the texture and clears it to 0. A client loads it together with `vis.depth` and `vis.motion`, tests depth with Greater (reversed Z) and writes all three.
- `SUN_DEPTH` (`trees_broadleaf.sun_depth`, Depth32Float, 2048 square): depth of the tree casters along the sun, 512 m wide around the camera (25 cm texels), 1,024 m deep, reversed Z, cleared to 0 (empty). Clients load it and add their casters with the matrix of `TreesBroadleaf::sun_projection(camera, sun)` (camera-relative ECEF metres to clip). It holds only casters whose shadow can reach the view ([ADR 0111](../../docs/decisions/0111-exact-work-skipping.md)), so it must not be read at points outside the view.
- `tree_shadows()`: false with `STW_TREE_SUN=0`. `SUN_DEPTH` then does not exist, and a client must not add a pass that writes it.
- `shrubs` names both textures by copied strings, which neither the compiler nor `tools/gates.py` ties to this list.

**Trees placed by another layer** ([ADR 0026](../../docs/decisions/0026-extra-trees-in-the-broadleaf-pass.md), used by `trees-conifer`; the app adds alpine tree islands).

- In: `ExtraTrees` to `TreesBroadleaf::new`: archetypes, one `SpeciesOptics` per archetype species (still required, but its colours have not reached the screen since ADR 0106), a placement function (`ExtraPlaceFn`: centre in degrees, radius in metres), handover distances (m), and the `ExtAppliedFn` told each placement when it starts being drawn. Each `ExtTree` has its stem base (ECEF, m), height (m), yaw (radians), seed, handover hash, and an index into the archetypes handed in. An index wrapped below 0 picks one of this layer's own crowns, which this layer then draws (the app's alpine willows).
- Out: `TreesBroadleaf::with_extra` gives the anchor's ENU axes and this frame's `ExtInst` list. This layer has placed the trees, applied the handover fade, and dropped those under 1 pixel or neither in view nor casting. It does **not** draw them: the caller draws wood and foliage for `visible` into the frame and for `casts` into the sun map. `ExtInst::rel` is the stem base relative to the camera in the anchor's ENU axes (m), `rot` the cosine and sine of the yaw.
- `TreeFrameInput` (camera, sun, weights, snow, wind) must be the same value for this layer and the client. Call `TreesBroadleaf::set_frame` first: the list and the axes come from it.
- **Not a contract:** `grow::{Archetype, Mesh, Vertex, Rng, LODS}` and the other `grow` items. `trees-conifer` builds its meshes with them today, and ADR 0310 (step 2) ends that (task trees-broadleaf-0014).

## Budgets

- GPU: proposed 2.0 ms in the Valley View profile (ADR 0019: 41.7 ms frame, aim 33 ms) at 1920 x 1080 on the RTX 4070 SUPER. The Dive budget (ADR 0017: vegetation 3.0 ms shared by all plant layers) is not claimed yet.
- Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450): `trees_broadleaf.draw` valley-trees 0.34 / 0.34, owner-lowsun 0.16 / 0.16, owner 0.12 / 0.12, olympus-air 0.11 / 0.11; `trees_broadleaf.sun` owner-lowsun 0.49 / 0.49, olympus-air 0.19 / 0.20. No view stands in a grove. The RTX 4070 SUPER has not been timed on this build.
- CPU: cull and bucket per frame (about 37,000 placed trees); placement on a thread when the camera moves 1 km.
- VRAM: archetype library about (see log) MB, instance buffer 4 MB.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `trees_broadleaf/gpu_p99_ms` | Valley View stand and walk, 4070 SUPER | <= 2.0 | not measured |
| `valley-view/bark-detail` | blanche-bark frame 1000, sigma 3 high-pass RMS | improve over 0.36 | 2.06 in trial 04 |
| `trees_broadleaf/judge_*` | judge set (bench/judges) on live stills vs riparian cottonwood photos (`$STW_DATA/refs/valley-view/trees/`) | to be set from the first run | not measured |
| `trees_broadleaf/crown_gap_fraction` | archetype side silhouettes vs published crown porosity of deciduous trees in leaf | within 0.05 | not measured |
| `trees_broadleaf/crown_area_err` | rendered crown projected area vs the placement target (ecology `crown_area_contract_err`) | <= 5% | not measured |

## Reference material for evaluation

Public domain and CC photos of Wasatch Front riparian cottonwoods in summer, under `$STW_DATA/refs/valley-view/trees/` (evaluation only, never read by the engine).

## Open questions

1. Riparian tree cover from ecology is 13.5% (Inter-Mountain Basins Montane Riparian, BpS class midpoints), which draws about 14 trees per ha: sparse next to real valley cottonwood galleries. Is the BpS midpoint the right cover for mature gallery forest along perennial creeks?
2. The raw LANDFIRE map put the viewpoint in Gambel oak (1098). [Ecology v2](../../docs/research/natural-valley.md) places it in steppe. Check nearby trees against the corrected field and creek locations.
3. Cast shadows on the ground: only `lighting.sun`'s screen-space contact term sees trees today; cascades need caster geometry in render-core's pools.

## Log

- 2026-12-11: layer created (trees-broadleaf-0001). Species table, placement through ecology's field, procedural archetypes (5 species x 4 variants x 3 LODs), live pass behind `--trees`.

### 2026-12-24, aspen groves afar (proposed ADR 0113)

- Far crowns read as flat plates on white stilts because the stems kept beyond 230 m were widened up to 3.3 times. They now have their true size, at least 35% of them stay, and a trunk under a pixel hands over to a deep crown.
- A merged far leaf (`leaves.slang`, mountain species and narrowleaf cottonwood) stands for many tilts and gets little of the sky's reflection. One tilt and an open sky had made pale specks and blue-grey crowns.
- Mountain species root only in soil and up to 40 degrees (`place::Ground::soil`, `pass::Site`).
- Stand stems do not depend on the camera's anchor (test `aspen_stems_do_not_depend_on_the_anchor`). Open: single trees still take their density from the cell area at the anchor, and about one in ten thousand changes.
- `STW_ASPEN=0` plants no aspens, canyon maples or birches.

### 2026-12-12, trees-broadleaf-0005, measured canopy pilot

This is a bounded replay. With both `--forest --trees`, `STW_CANOPY_TILES` replaces placement for the whole run. Use only inside the measured study area. Existing defaults are unchanged. Run from the repository root with NumPy, SciPy and pyproj installed.

```sh
python layers/trees-broadleaf/tools/canopy.py "$STW_DATA/derived/geology/lidar_canopy/v2/chm1m" /tmp/oly-canopy13
export STW_CANOPY_TILES=/tmp/oly-canopy13 STW_STAND_CROWNS=0
```

Use a fresh directory after a recipe change. For the live west replay use `--path olympus-west`. For the separate near diagnostic use `--path layers/trees-broadleaf/tools/canopy.path.toml`. Both use the same trees. One mesh per occupied 200 m patch tracks the outer returns at 2 m spacing. Four horizon angles per vertex approximate sunlight. At 410 to 220 m individual crowns come in, at 360 to 190 m the mesh goes away. Maxima are observations. Species, widths and neighbouring extinction are estimates. Area per observed peak includes unresolved neighbours. Radius estimates for 6 to 10 m peaks ranged from 2.6 to 3.1 m across three tiles.

355 patches, 124950 peaks, 120.9 MB including archetypes. This is resident, no streaming. June with 21 UTC weather and cloud settings vbase=0.25,diffk=0.28. At 1080p on the L40S, earlier c93e2450 west pass with statistical crowns still enabled, 550 frames, frame p99 11.648 ms, GPU p99 8.100 ms, tree pass p99 0.194 ms. Below target FPS. No 4070 result. Near ground lacks full tree shadows. Keeping the surface down to 9 m created sheets between trunks and was rejected.

### Outputs under proposed ADR 0045, 2026-12-12

Tree shadows (disable with STW_TREE_SUN=0) add trees_broadleaf.sun_depth, 2048 square D32 reversed
depth covering 512 m. Use sun_projection for its camera-relative matrix.
The app applies the shadow to direct illumination of resolved receivers.
The explicit tree and ground paths participate. Separate stand and shrub
radiance and the lake bottom still need direct visibility integration.
The map uses LOD1 for stem and foliage casters at the 25 cm texel scale.
The camera selects its own LOD. Offscreen stems within 380 m can cast.
Run 17 on a dedicated L40S GPU lock, 1920x1080, 1098 GPU records per arm,
had whole-frame p99 7.235 ms off, 7.674 ms on, and shadow pass p99 0.156 ms.
Clocks were power limited, P0 median 2325 and 2310 MHz, maximum 2520.
Run 18 removes doubled spray coverage for the light pass. Retest timing
after that change. No reference desktop score or merge gate claimed.

Combined run 22 including the two trial surface light changes measured
7.998 ms GPU p99 on this path. Peak 37.340 ms, 1098 records, P0 median
2325 of 2520 MHz. The 512 m study cannot establish the whole Dive budget.

2026-12-12, valley-view-0019. At a fixed eye and sun, the same tree
swapped spray meshes when the field of view changed. For a 70 to 18
degree zoom (`--path blanche-zoom --step 2 --frames 0:200 --clock-rate 0`,
1080p, Blanche crown study, L40S), diagnostic reads of the 2048 square
shadow texture counted 88,264 empty/occupied changes and 271,707 depth
changes above 0.5 m over 99 frame pairs. Both counts fell to zero when
the caster used LOD1 for all camera mesh buckets. Mean occupied texels
fell 1.5%, from 773,496 to 761,953. This removes camera LOD changes
in cast shadows, while moving between distance bands still changes
which individual trees are drawn.

### 2026-12-12, trees-broadleaf-0007, Lake Blanche conifers

Measured crowns use the inverse horizontal stretch on rays in the original
crown volume. The rough needle sky lobe uses the cosine average of Schlick
Fresnel and the existing 0.47 shoot recollision estimate. Dry-ground bounce
is attenuated below the crown. The depth factors are approximations.
Distant patches carry their own local vertical for stable oblate gaps.
In measured LOD0 the two half-area sprays share the original attachment.
At close range the shader varies normal and transmission inside each shoot.

The study uses the app's `blanche-sundial` path, 1080p, target 2.25 px,
17 UTC, June 25, balanced look, D65, clear sky, `STW_TREE_SUN=1`,
the three measured tiles repacked by `apps/stw/tools/sundial_crowns.py`,
and the existing `STW_NEEDLE_SCALE=1.3,0.66,1.13` override from trial 04.
The override is study-specific. Evidence comes from the owner's gallery
`blanche-trees-*` and evaluation photos 00 and 08 under `refs/blanche`.
These are image diagnostics, not physical calibration targets.

| Trial | Check | Before | After |
|---|---|---:|---:|
| 01 to 03 | Luma p90/p10 at 8, 15, 19 s | 2.32, 1.70, 1.87 | 9.04, 3.46, 6.44 |
| 03 to 04 | Crown saturation p90 at 8 and 19 s | 0.86, 0.82 | 0.72, 0.68 |
| 04 to 06 | Far canopy 3 px structure tensor coherence at 8 s | 0.468 | 0.276 |
| 08 to 13 | Interior of bright patches at 16.8 s on the approach | 4.19% | 2.32% |
| 08 to 13 | Full geometry library | 51.9 MB | 54.3 MB |

Crop rectangles (x, y, width, height) in 1920x1080 images. The first
three use Rec.709 weights on JPEG codes at (1560,458,79,199),
(1120,875,305,155) and (1110,480,349,196). Saturation uses pixels
with G between 80 and 160, more than 6 above R and B. Photo crop
p90 was 0.53 and 0.71. The far crop (60,540,232,83) tests long
coherent edges. Its average luma increased from 63.9 to 68.5.
A few isolated tips still read as cones. The last two trials use
the `blanche-crowns` approach. Average the fractions of pixels whose
whole 5x5 neighborhood is brighter than 165 in (690,270,171,155)
and (873,172,159,115). At sigma 1.5 px, average high-pass RMS moved
from 14.74 to 14.57 levels. The shader alone reduced the bright
fraction further but retained the large planar silhouettes.

### 2026-12-12, trees-broadleaf-0008, shared bark and contact

Bark shading uses periodic circumferential cell addresses, axial distance,
instance-local fibres, species colour and furrow depth. Reconstruct normals
from the height gradient. In the 0.8 m view (blanche-bark frame 1000,
x=652..1169, y=150..919) the standard deviation after subtracting a
Gaussian blur with sigma 3 px rose from 0.36 to 2.06 grey levels, mean
28.17 to 27.79. This measures detail only. It does not score realism.

Under proposed ADR 0046, root_contacts() after set_frame returns up to 16
bases as camera-relative ECEF xyz with radius w, in metres. The nearest
omitted base or 24 m bounds the fade. This supplements the directional
shadow with a local estimate of sky occlusion. The depth pass now defaults
on for trees, with STW_TREE_SUN=0 for comparison. The lower ring extends
below the terrain at every wood LOD. Measured bases use the same terrain
height callback as broadleaf and near conifer placement. The contact
estimate approximates multiple stems by one base. Ground at the interface
is sensitive to terrain mesh error, especially on banks steeper than 45°.

On the bare cottonwood crop (x=690..1199, y=764..849), mean grey level
fell from 94.81 to 89.48 in trials 10/11. Box elder (x=745..1099,
y=584..739) went from 81.09 to 78.14. At Lake Blanche frame 400
(x=846..1079, y=740..897) the mean fell from 75.04 to 73.15.

### Ground contact and wood, 2026-12-12

Proposed output under ADR 0046, `root_contacts()` after `set_frame`
returns up to 16 camera-relative ECEF bases and radii in metres. A zero
radius ends the active list. Fade at the first omitted stem or 24 m.
The ground resolve estimates the portion of sky blocked by nearby wood.
Each basal stem gets a proxy, including those in clumps. Sun shadows use a stable
mesh at detail level 1, including during camera zoom.

Both conifer and broadleaf bark share a periodic field of large plates,
smaller chips, grain and weathering. The height gradient perturbs the
normal. Furrows modify roughness and reflectance. At frame 1000 on
`blanche-bark`, 1080p crop x 652..1169, y 150..919, grayscale high-pass
RMS at sigma 3 rose from 0.36 to 2.06 in trial 04. Mean went from 28.17
to 27.79. This measures spatial contrast only.

Measured bases now sample the same terrain callback as procedural ones.
The Blanche sample had 11,905 stems and up to 0.67 m of disagreement.
Trial 13 over-widened the cottonwood, whose generator already widens the
first segment. Follow its existing lean and taper through the added rings.
Check the split stem at 40.699954,-111.909282 looking west at pitch -20,
the cottonwood at 40.700043,-111.910651 at -19, and `blanche-roots`.

### 2026-12-12, trees-broadleaf-0009, dynamic snow

Run `blanche-boughs` with the Blanche tree tiles, `--snow`,
`--utc 2013-02-01T17:40 --clock-rate 1` and `STW_PLANT_SNOW=cycle`
for a 16 s compressed weather test. See proposed ADR 0047 for fixed
states and the default age ramp. Both the camera and sun pass droop
the branch skeleton. Spray coverage follows the tapered twig masks.
The far patch uses sky access and relief. This models the appearance
of unloading without simulating mass transport or falling clumps.

Compare [Wasatch fir](https://townlift.com/2022/12/wasatch-wilderness-subalpine-fir-abies-lasiocarpa/)
for visible dark underlayers and [Snowbasin](https://www.snowbasin.com/discover/your-guide-to-snowbasin/)
for bright continuous clumps at high load. Early circular deposits
repeated around each tier in the moving shot. Widening the existing
spray distance field removed most discs. Some thin trees still show
the repeated tier spacing and weak ground contact on snow.

Trial 05, `blanche-crowns` frame 1630 at 1280x720. Fix the dry image
mask at G > max(R,B) + 4, 480441 pixels. The fraction with 8-bit gray
above 140 is 0.022% dry, 5.706% dusting, 24.739% loaded, 15.334% wind,
3.756% thaw. A response diagnostic only, not a likeness score.

### 2026-12-13 measured forest structure, 0010

The [Utah Geological Survey photograph](https://geology.utah.gov/potd-march-14-2017-big-cottonwood-canyon-wasatch-range/)
and [Lydia's lake view](https://www.lostwithlydia.com/destinations/usa/ut/Weekend-in-Salt-Lake-City/)
show narrow uneven leaders, bare stems and young growth among mature trees.
The [June trail photos](https://www.beexploring.com/tripreport/lake-blanche/)
also show substantial lower broadleaf growth. The trail and high lake have
different vegetation. Keep the measured high forest conifer-dominant.

Trial 12 uses the same measured 11,905 canopy maxima as 01. The outer
lobes take pigment and snag identity from the closest measured stem in
plan view. The individual meshes retain those identities across LODs and
sun passes. Pitch, asymmetry, lean and spread vary per measured crown.
Tree age, wax, pigment loss, the 1/32 snag rate and 5,306 juvenile positions
are inferred. The survey does not measure those parameters. Juveniles
occur in clusters between mature neighbours within a 16 m ECEF cell,
leaving isolated trees alone. Heights range from 1.5 to 7.3 m. The
measured placement grounds them on the runtime terrain and gives small
trees a shorter draw range. Offscreen shadow casters skip camera draws.

Review gallery forest-01 vs forest-12. Use blanche-crowns frames 0, 900,
1680 and stand 40.603650,-111.690800 heading 176 pitch 5 eye 1.7 FOV 62,
2012-06-25 17 UTC. At 1920x1080, walk crop (220,510)-(1400,750)
changed from 20.27% to 23.42% pixels with G > max(R,B) + 4. This is a
green-pixel diagnostic only. The same metric in the aerial crop
(660,530)-(1440,720) drops from 59.42% to 45.06% with warmer pigments.
Still missing are uneven broken leaders and complex multi-age edges.
The crown envelope drops the woody snag skeleton beyond handoff.

L40S exclusive lock with 60 Hz pacing, desktop unused, trial 02 vs 13.
Approach average 55.55 to 56.11 fps, wall p99 33.342 to 33.359 ms,
no frames over 34 ms in either run. Walk average 55.82 to 51.79 fps,
p99 33.363 to 49.999 ms. All five candidate frames over 34 ms were in
the first five intervals, worst 300.08 ms. After removing the first 60
intervals from both walks the averages were 59.65 and 59.81 fps, p99
16.705 and 16.691 ms. Median P0 clocks ranged from 2145 to 2325 MHz
below peak 2520, so isolated pass savings are inconclusive. The strict
30 fps floor at startup and reference-machine gate remain open.

### 2026-12-13. Measured vegetation, Lake Blanche

Prototype, ADR 0056. Compare grove-01 and grove-14 using shore.path.toml
at 1280x720 with --step 2 --record-fps 50. Run tools/shore_score.py on
the movie files. The largest jump at the 19 anchor changes relative to
neighbour frames fell from 1.436 to 1.027. Warm pixels in the tree crop
fell from 3229 to 31. Turning off transmission alone left 3139. Most of
the apparent bright needle edges were ground pixels lit with depth quads
spanning both tree and hillside. Use the stored ground normal in those gaps.
Remaining issues include bright foreground stalks and discrete mesh switches.
See gallery/2026-12-13/grove and journal/2026-12-13.md for timings.

Grove-26 and 27 restrict the blade lighting correction to exposed stone.
Compared with 21 and 22 the meadow median returned from 149.5 to 133.6
while shore p95 stayed near 156. The approach had 27 warm pixels and a
1.0304 peak snap ratio. Pale grass still forms a band on approach.

### 2026-12-13, shared surface wind (weather-0006, review)

Mesh trees, including near conifers, share one height-dependent bend for camera and shadow draws. Height and slope displacement vanish at the root. Measured canopy meshes use height in uv.x and mean flexibility so overlapping tiles agree. The 1.15 s response time is provisional. See [proposed ADR 0074](../../docs/decisions/0074-surface-wind.md).

### 2026-12-13, crown gusts (weather-0010)

[ADR 0076](../../docs/decisions/0076-crown-gusts.md) adds 32 bytes to the frame for advected pressure. Each stem, its foliage and shadow draw use the same base. The measured canopy estimates the root vertically below each vertex. [Lake Blanche comparison](../weather/README.md) covers still air, replay and wind.

### 2026-12-13, skylight through the crown (0012)

The old needle shader sampled straight up through a tall ellipsoid and applied a second height penalty. Mix that vertical transmittance with a second ray at 0.6 vertical cosine, pointing away from the stem. Use the local crown gradient to weight it toward the lower and outer shoots. The two directions approximate sky access. Other trees and terrain can still block that side of the sky.

In 1600 by 900 shots, the lower spray crop (x 735 to 999, y 475 to 624) had the following median luma values out of 255. The sky control (x 0 to 539, y 0 to 219) stayed fixed in each pair.

| Look or response | Runs | Vertical | Two rays | Sky |
|---|---|---:|---:|---:|
| Balanced | 279, 291 | 1 | 16 | 173 |
| DoRF | 298, 301 | 3 | 12 | 195 |
| Camera | 299, 302 | 4 | 13 | 174 |
| Phone | 300, 303 | 1 | 4 | 147 |

Balanced replaces the response curve. Runs 289 and 290 repeated 279, and 292 and 293 repeated 291. Use `--look off` to isolate response. With phone response 65% of the crop still sits at luma 5 or below. This is a clipping diagnostic, not a calibrated radiance target.
- 2026-12-14, valley-view-0033, [proposed ADR 0081 and metrics](../../docs/decisions/0081-millcreek-distance.md). At distances where leaves no longer resolve, mix a provisional 22 to 46% woody share into the card response, weighted toward crown interiors. Keep each species’ own bark and leaf colors. The initial 12 to 32% trial gave 24.0. The open growth habit and missing long shadows remain visible at Mill Creek.

### 2026-12-24, single-leaf crowns and groves (proposed [ADR 0094](../../docs/decisions/0094-single-leaf-crowns.md))

`src/crown.rs` replaces the card generator for this layer's species, `shaders/leaves.slang` draws the leaves. Six review poses: `tools/tree_set.sh OUT ""` on the pod. Near trees read well only in sun, so all poses but `tele` run without clouds. Earlier poses under a cloud hid the sunlit response.

### 2026-12-24, aspen groves by clone (proposed [ADR 0113](../../docs/decisions/0113-aspen-clones.md))

Species 6 to 9: quaking aspen, bigtooth maple, water birch, chokecherry. Bark and leaf season: `shaders/aspen.slang`; clones and season: `layers/ecology` (`clones.rs`, `clones.slang`, `season.slang`). Review views on the pod: `tools/aspen_set.sh OUT "inside edge top far" "jun sep jan"`, one engine start per date.

- Cost is the open problem: 6 to 12 ms for the tree draw plus 3 to 6 ms for the tree sun map in and above groves (L40S, shared runs, indicative), about 0.1 ms before. Not timed on the reference machine.
- A stem's fade-in must use the unclamped distance ratio. With the clamped one, 1 in 6 stems beside the camera was hair-thin.
- Autumn colour is its own reflectance and transmittance. Multiplying the green optics made the pale underside reflect twice the light it met.
- Season days are estimates and ignore elevation. Standing dead stems (21% measured) and clumped spacing are not in yet.

### 2026-12-24, ground shadow past the sun map

`src/far_shadow.rs` adds `trees_broadleaf.far_shadow` (Rg16Float, 2048 square, two layers): leaf optical depth on the plane across the sun, and that times the leaves' height. Rings of plus or minus 922 m (0.9 m texels) and 2,765 m (2.7 m texels) around the camera. Every placed broadleaf splats 48 or 12 of its own leaves, so the shadow has the drawn crown's shape. The app reads it through `shaders/far_shadow_read.slang` and `far_projection`, for ground past the 512 m sun map. The rings are drawn again only after 40 m of camera travel, 0.002 rad of sun or a new placement.

- Blind review at 0.6 to 2 km, low sun: new, clearly. [Before and after](../../gallery/2026-12-25/valley-trees-02-far-shadows.jpg).
- Lookup: `app.surface_resolve` 0.10 to 0.11 ms (L40S, shared, indicative). The redraw is submitted outside the frame graph: +0.26 ms in the valley (25,109 trees) and +0.65 ms at Olympus (91,898), wall time on the shared L40S (`far_shadow_redraw_time`).
- No correction for shadow already in the satellite colour. Measured on v5-june at 30 m cells, green albedo under half tree cover is 7% (valley) and 8% (Olympus) below bare cells, crown colour included. If the colour held these trees' shadow at the overpass (sun 23 deg off the zenith) it would be about 45% lower.
- Three more splats per tree stand for the trunk. `STW_TREE_FAR=0` switches the lookup off for comparisons.

### 2026-12-24, crowns from separate masses

`grow_crown` places 5 to 10 leafy masses of different heights (one or two leaders), each a cluster of 4 to 7 lobes, and a skirt of smaller ones low on the outside. One side is thinned. Cottonwood and box elder fork lower into 3 to 5 heavy limbs. Leaf reflectance and transmittance are the measured medians of [measured-optics](../../docs/research/measured-optics.md), the reflectance less 0.02 of gloss that the shader adds itself. A leaf now stores only the foliage within 1.4 m. The tree sun map, or the crown's mean density past it, holds the rest.

- Blind reviews against the merged crowns: near side view new (moderately), creek row new (clearly), Olympus oaks new (small margin, colour). [Before and after](../../gallery/2026-12-25/valley-trees-03-crowns.jpg).
- Without the skirt the near tree lost: long bare limbs under a flat top.
- Forks: wood narrows by at most a fifth of its length, and a limb starts with a collar, so the trunk no longer ends in a shoulder. Blind: new. [Before and after](../../gallery/2026-12-25/valley-trees-04-forks-leaves.jpg).
- Near leaves (every leaf drawn, 5 to 12 pixels long and up) get a curved outline with a stalk, cut in `leaves_near_fs`. Blind: new, side and backlit. A fan shape 1.3 times larger split the reviews, a sharp deltoid lost both. Draw cost +0.03 to 0.09 ms (L40S, shared, minimum of 60 frames).
- Aspen, maple, birch and chokecherry keep the closed layout (`shell`). As separate masses, 1 aspen shape in 5 had 48% of its leaves on the bare stem (`single_leaders_have_a_bare_stem`).
- Far shadow heights are now over a plane fitted through the trees' feet. Half floats summed at 500 m above zero gave up to 1.9 m of error (p99, simulated); near zero it is 0.04 m.
- Twigs end where their sagging leaves end and turn to the camera. The worst gap from a leaf to its nearest twig went from 0.31 to 0.13 m (cottonwood v0), but only the turn made twigs visible: flat ribbons vanished edge on. Blind: new, side (clearly at full size) and backlit (modestly). [Before and after](../../gallery/2026-12-25/valley-trees-05-twigs.jpg). No measurable draw cost.
- Limbs: before colonisation one limb is led into each mass from the wood that needs the least turn, and a limb is at least 0.0095 x reach^1.15 m thick (reach: metres to its farthest twig), so masses no longer hang on wires. Fremont trunks went from 0.078 to 0.055 of the height. The measured 90th percentile is 0.037 ([crown-allometry](../../docs/research/crown-allometry.md)), but those are forest trees; 0.045 with the old thin limbs lost both blind reviews.
- Twigs are chains of 2 to 4 straight pieces that bend under their load (size bytes 252 to 255, thick to thin, one length per crown). Leaves sit in bunches of 3 along a shoot and 5 at its tip, on petioles (`LeafShape::petiole`). About 3 boughs in 10 are nearly bare, so sky shows between the bunches. Blind, with the limbs: new, 3 of 3. [Before and after](../../gallery/2026-12-25/valley-trees-06-limbs-bunches.jpg).
- Bark (`shaders/bark.slang`): staggered plates with the distance to the nearest furrow in metres, a 6-step march along the eye ray into the furrows and a 3-step march to the sun. Thin limbs and the upper stem stay smoother. Stems over 0.18 m radius have 22 sides (12 before), lumps, and root ribs at the foot (`swell` in `grow.rs`). Blind at 2.5 m: new, clearly. [Before and after](../../gallery/2026-12-25/valley-trees-07-bark.jpg). A cut of the outline in the pixel shader (discard where the ridge ends) was tried twice and dropped: sky showed through holes inside the trunk. Notches in the outline need geometry. Also open: plates broken across with lifted ends, and a redder brown.
- Individuals (`LIVES` in `crown.rs`): the five shapes of cottonwood, box elder and peachleaf willow are full, veteran (thick, dead spars above the crown, broken limbs), young, leaning, and suckering. `shape_of` picks by size: below 0.6 of the largest height young, full or leaning, above it the other four. A grid that keeps equal shapes apart was tested on the real positions of 143 cottonwoods and did not help (26% of nearest neighbours equal; 20% is chance). Dead wood carries `DEAD_WOOD` in `Vertex::meta`: mask it before reading a radius. Blind, against the bark step: two early versions won 2 of 2, the final one won the grove (narrowly) and lost a single veteran at 40 m (small margin: hole in the crown, trunk bends out of it). [Before and after](../../gallery/2026-12-25/valley-trees-08-individuals.jpg).
- Mountain streams (`Rocky Mountain Montane Riparian`) always get the canyon mix now. It hung on `STW_ASPEN=1`; without it 25 m Fremont cottonwoods stood on the slopes as pale blue giants beside 10 px conifers. The canyon mix also matches the far stand's form there (radius 4 m). The blue specks are leaf undersides: without them blue over green of the brightest quarter at olympus-air fell from 0.71 to 0.66, without the sky sheen only to 0.69. Both cottonwoods' undersides now have the hue of the only measured one (aspen, 0.57); their brightness is still an estimate. Far crowns use the leaves' ground colour (0.20, 0.17, 0.11). [Before and after](../../gallery/2026-12-25/valley-trees-09-slopes.jpg).
- Open, from the critic: few limbs show inside the crown, low masses look like pompoms on a bare hook, leaves look too big at 25 m, and leaves against the light do not glow (foliage-light).

### 2026-12-24, aspen groves by clone (proposed [ADR 0113](../../docs/decisions/0113-aspen-clones.md))

Species 6 to 9: quaking aspen, bigtooth maple, water birch, chokecherry. Bark and leaf season: `shaders/aspen.slang`; clones and season: `layers/ecology` (`clones.rs`, `clones.slang`, `season.slang`). Review views on the pod: `tools/aspen_set.sh OUT "inside edge top far" "jun sep jan"`, one engine start per date.

- Cost is the open problem: 6 to 12 ms for the tree draw plus 3 to 6 ms for the tree sun map in and above groves (L40S, shared runs, indicative), about 0.1 ms before. Not timed on the reference machine.
- A stem's fade-in must use the unclamped distance ratio. With the clamped one, 1 in 6 stems beside the camera was hair-thin.
- Autumn colour is its own reflectance and transmittance. Multiplying the green optics made the pale underside reflect twice the light it met.
- Season days are estimates and ignore elevation. Standing dead stems (21% measured) and clumped spacing are not in yet.

### 2026-12-24: shade with the sun's real size (ADR 0135, swarm plant-shadows)

- A second sun depth map (`trees_broadleaf.sun_near`, 56 m wide, 2.7 cm texels, leaves of at most 6 cm) and one reader for both maps (`plant_sun.slang`): each texel hides the sun's disc as seen from its own height. Leaf shapes near a twig, soft edges under a tall crown. `shrubs.near` casts into both.
- Crowns now take the far rings' shadow of their neighbours too, from leaves 8 to 16 m up the vertical.
- Blind review: new in all seven comparisons (under a crown, tree foot twice, oak leaves, sagebrush, oak hillside twice). [Before and after](../../gallery/2026-12-25/plant-shadows-01-near.jpg).
- Cost (RTX 4090, shared, indicative): `sun_near` 0.20 ms beside a grown tree, `shrubs.near_sun_fine` 0.10 (sage) to 0.58 ms (inside oak), resolve +0.05 to 0.09 ms.
- Open: the shade is too blue and too dark on soil (ambient light, lane gi).

### 2026-12-25, col-trees, measured numbers for eight broadleaf trees

The species agents' tables ([docs/research/species/](../../docs/research/species/)) replaced judged values in `species.rs`; `forms_match` holds the entries to `src/forms/*.rs`, whose own tests run with the crate.

- **Which cottonwood grows** now follows height above sea level (`place::narrowleaf_per_mille`, 302 local records, crossing near 1,430 m, a soft band from 1,250 to 2,050 m). The valley floor stays mostly Fremont, the canyons are narrowleaf.
- Fremont cottonwood 14 to 20.5 m with a broader, smaller blade; narrowleaf cottonwood 14 to 22.5 m (was 10 to 17); box elder 5.5 to 14.5 m with leaflets twice as wide; bigtooth maple 4.5 to 10.5 m, leaves without the gloss the shader adds itself; water birch in clumps of 12 to 22 stems, 0.9 as wide as tall; peachleaf willow's blades hang 10 to 25 degrees from straight down; chokecherry colours and blade.
- Not taken: narrowleaf's measured blade (0.080 m; the tree keeps 0.095, 1.8 times the leaf memory instead of 2.8) and willow's (0.09; keeps 0.105). Both are cost, not doubt about the value.
- Open: thickets, sprout groups, leaning trunks and young cottonwoods (`forms/*.rs` have them as pure functions, nothing calls them yet). Aspen's leaf reflectance still holds 0.02 of gloss that the shader adds again (told to lane aspen).

- 2026-12-24 lake shores (view-lake). `shore.rs`: willow belts within 14 m and 2.2 m above subalpine lakes, broken into thickets, absent on steep or bare rock. New species `DRUMMOND_WILLOW` (Salix drummondiana), leaf optics estimated. Open: the shrubs read as separate balls; a thicket needs joined crowns and visible stems at the foot. [Before and after](../../gallery/2026-12-25/view-lake-03-willows.jpg).
