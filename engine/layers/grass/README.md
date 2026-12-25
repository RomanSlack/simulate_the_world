# Layer: Grass (`grass`)

**Maturity:** M2 (Prototype in the live engine, behind `--grass`)
**Bands:** B3-B6 (valley floor, from a 100 m view down to the walker's feet)
**Depends on:** `ecology` (community field, ADR 0012), `terrain` (heights, depth), `planet-shape` (offset anchors), `procgen-core` (placement hashing), `render-core` (frame graph)
**Depended on by:** `plant-motion`, `sound-wind`, `ground-litter` (future)

## Purpose

Draws the herbaceous ground cover of the Valley View: pre-settlement bunchgrass steppe on drained flats, basin wildrye on moist bottoms, saltgrass and alkali sacaton on saline ground. Not responsible for shrubs (sagebrush, rabbitbrush: `shrubs`), trees and Gambel oak (`trees-*`), forbs and flowers (`flowers`), or bare-soil colour where ecology says nothing grows (`terrain`, `materials`).

## What reality looks like

Late June, Salt Lake Valley floor, 1,300 to 1,400 m, pre-settlement:

| Species (USDA code) | Height, leaves / culms | Habit | Late-June state | Source |
|---|---|---|---|---|
| Bluebunch wheatgrass (PSSP6) | 0.3-0.4 m / 0.6-1.0 m | bunch, crown 10-25 cm, glaucous | seed ripening, about half cured | USDA Plant Guide PSSP6; ESD R028A |
| Sandberg bluegrass (POSE) | 0.1 / 0.2-0.4 m | small bunch | fully cured by June | USDA Plant Guide POSE |
| Indian ricegrass (ACHY) | 0.3 / 0.3-0.6 m | involute leaves, open panicle | cured | USDA Plant Guide ACHY |
| Needle-and-thread (HECO26) | 0.25 / 0.3-0.6 m | involute leaves, long awns | mostly cured | USDA Plant Guide HECO26 |
| Basin wildrye (LECI4) | 0.6-0.9 / 1-2 m | large coarse bunch, crown 0.3-0.6 m | green with cured heads | USDA Plant Guide LECI4 |
| Saltgrass (DISP) | 0.1-0.2 m | rhizomatous sod | green | USDA Plant Guide DISP |

Cover and spacing: the curated reference set (`$STW_DATA/refs/valley-view/grass/targets/`, wide-native-field group, East Butte ID series by Matt Lavin, CC BY-SA) shows near-continuous foliar cover from a standing eye (60 to 90 %, almost no bare soil visible beyond about 5 m), basal spacing 20 to 50 cm, seed heads standing above the leaves, a field that leans one way in the wind, and a mix of grey-green living leaves with golden-tan cured culms. Measured ground-band statistics of that group: CIELAB of the lower 45 % L 52.9, a* -0.8, b* 27.6 (tools/ground_lab.py; north-of-slc group L 51.0, a* 1.7, b* 20.5); texture (mean |Laplacian| / mean luma) 0.274 (tools/ground_score.py, 34 tiles).

Reflectance (linear sRGB albedo): cured grass 0.36, 0.28, 0.10 and live bluebunch leaves 0.075, 0.115, 0.055, hand band-averages of the shape of published dry and green grass spectra (USGS splib07, ECOSTRESS); not yet integrated from the library files (open).

Composition shares from ecology's community map (ESD production shares via composition.csv). The raw map mixed oak and steppe around the viewpoint. The [field v2 census](../../docs/research/natural-valley.md) assigns all 55 forward cells within 300 m to sagebrush steppe.

## Representation per scale band

| Distance | Representation | Source | Handoff |
|---|---|---|---|
| 0-54 m | explicit clumps in four buckets (128 x 6, 64 x 4, 16 x 2, 6 x 1 blades x segments): living, cured and weathered leaves, broken and kinked blades, seed heads by species, round forbs | ecology.clump lattice (level 26, 4 candidates per cell), species, age, tone and flowering by integer hash | full to 22 m, then thinned by integer hash to 54 m with width compensation; the canopy fills the residual |
| 22-285 m | far tufts: one per level-24 cell, 6 wisps each (`place_far_cs`, species id 131), so the field keeps a broken silhouette | the same community and exclusion fields | fade in as explicit clumps thin out, out 180 to 285 m |
| 0-26 m, on the ground | sun, sky and thatch shade round each tuft foot (`tuft_foot`, reads `grass.emergent`) | the placed clumps | fades 9 to 26 m to its own mean |
| beyond 54 m (and between clumps everywhere), to 8.5 km | canopy pass over the terrain: interspace ground (`ground-litter/shaders/steppe_floor.slang`) plus residual clumps as a Boolean gap fraction, C = 1 - exp(-lambda (1-b) A(theta) fill), A = pi r^2 + 2 r h tan(theta_v); clump shade = the blades' own shading function averaged over azimuth and lean | profile tables derived from the species table | alpha by ecology grass share (lookup warped by planet-fixed noise so community edges are organic), faded out 6.5-8.5 km; same mean reflectance as the blades (derived, not tuned: ADR 0010); lit with terrain's own smooth normals (height_at_key level 20 in a 512 x 35 m window) |

## Inputs

- Ecology `CommunityField` pages S14 and S19 (community ids and weights); BpS names map to four profiles in `src/species.rs`.
- Terrain `height_at_key` (CPU, a 256 x 256 grid around the camera, rebuilt when the snapped anchor moves), `vis.depth` and `app.surface_ldr` (the forward-shaded terrain).
- Engine lighting: sun direction, terrain's direct weight S and sky weight K.

## Outputs (contract)

Fills the `vegetation.envelope` slot for herbaceous cover when `--grass` is on: writes colour into `app.surface_ldr` (terrain's 8-bit forward-shade convention) and depth into `vis.depth`. Timing group `grass`.

`grass.surface` (Rgba16Float), read by the resolve: r blade coverage of the pixel; g that coverage times the direct sun's share of the blade shade; b (1 - r) times the direct share of the canopy and ground shade; a canopy coverage. `grass.emergent` is cleared and written every frame, also without snow.

## Budgets

ADR 0017: 2.75 ms when grass fills the view (x4.17 in the ADR 0019 Valley View profile). Measured: see Metrics.

Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at e08097b9; (a) at 1e2b7bcb, (b) at 40c8a450), place, canopy and draw together: owner 2.54 / 2.59, vv001 2.58 / 2.65, owner-lowsun 2.58 / 2.64 (a), vv009 2.36 / 2.41 (a), valley-trees 1.97 / 2.02 (a); Dive at 31 km 1.45 / 1.47 (a), 88 m 0.99 / 1.01, summit 1.60 / 1.63 (b). The RTX 4070 SUPER has not been timed on this build.

## Metrics

| Metric | Scene | Target | Current |
|---|---|---|---|
| grass GPU ms p50 | Valley View stand view, 1920x1080 | < 2.75 (ADR 0017) | 1.66 RTX 4070 SUPER (exclusive, desktop in use); 0.82 L40S |
| frame GPU total p50, grass off / on | same | profile 41.7 ms p99 (ADR 0019) | 3.01 / 4.55 ms (4070 SUPER) |
| ground-band CIELAB at matched exposure vs wide-native-field (L 52.9, a -0.8, b 27.6) | stand, south, w1-w4, lower 45 % (tools/ground_lab.py) | within 3 in a*, b*, L* | v10: L 46.7, a -4.7, b 26.3 (v9: L 47.5, a -4.2, b 26.1; v8: L 47.2, a -3.9, b 28.2; v7: L 48.4, a -3.1, b 14.9) |
| ground-band texture, mean abs Laplacian / luma (ref 0.274) | stand, south, w1-w4 tiles | 0.27 | v8 1.04, v7 0.63 (aliasing of sub-pixel blades; no AA in the engine) |
| judge set (18 tiles vs 34): stats_z_mean / kid_inception | same | lower | 2.59 / 145 (v5: 2.80 / 170) |
| clump density, steppe | ecology profile | basal spacing 20-50 cm (refs) | 16 clumps/m2 (stand-in for ecology class_t24) |

## Reference material for evaluation

`$STW_DATA/refs/valley-view/grass/targets/` (lead-curated, manifest.jsonl with licences and authors) and `$STW_DATA/refs/valley-view/grass/select/` (25 Commons photos, credits.jsonl). Evaluation only.

## Open questions

- ecology-0006 `class_t24` (herb stratum density) is not published yet; clump density per profile is a stand-in from the species table.
- Self-shading inside a tuft is a height-fraction stand-in, not derived.
- Wind uses the shared surface response in ADR 0074. The growth lean stays fixed.
- Integrate cured and green grass albedo from USGS splib07 / ECOSTRESS files (current values are hand band-averages).
- Check the overlap between distant shrub cover in the grass pass and the separate `--shrubs` pass. The corrected field places Gambel oak farther from the viewpoint.

## Log

Every attempt is in `experiments.jsonl`.

- 2026-12-11 (grass-0002, claude-agent-grass1): v1 in the live engine behind `--grass` (gallery 970); owner rejected it as far too sparse. v5 density x2.3 and wind lean (gallery 971). v7: canopy no longer re-lights the Wasatch (it covered every pixel ecology maps as steppe or oak; now fades 1.2-2 km), dry-grass reflectance from spectral data, explicit blades to 60 m (gallery 972). Grass 1.66 ms p50 on the 4070 SUPER at the stand view.
- 2026-12-11: v8/v9 colour (gallery 973, 974): cured and green albedo from the shape of published grass spectra; chroma at matched exposure 15 -> 26.5 (photos 27.6). Canopy lit with terrain's own normals; ecology lookup now maps east/north metres to the lattice correctly (it assumed i = east, j = north).
- Open after v7 (the 100 m step was fixed in v10): greyer than the photos (partly upstream: bare engine ground saturation 0.31 vs photos 0.46); pixel aliasing of sub-pixel blades (no AA in the engine); terrain-0013 lidar grading: not assessed at this standpoint (the low rise south of the old standpoint is out of this camera's view).
- 2026-12-11: v10 (gallery 975): the straight seam in the 100 m view was the canopy's leaf average (8 azimuths, each flat leaf flipped toward the eye); now 16 azimuths weighted by projected area. Patch field (integer value noise, 4.4 and 17.6 m) varies clump density and the cured/green mix; the canopy uses the same field prefiltered. Grass 1.1 ms p50 at the stand view on the L40S.
- 2026-12-11: v11 (gallery 976): with the owner's full profile (`--clouds --trees --materials analytic`) main's grass turned to dark speckle. Bisected to `--materials`: the resolve applied ground detail and the depth-derivative normal to blade pixels. Grass now publishes `grass.surface` (blade shade with a = 1 + direct share, the trees convention; canopy a = coverage); the resolve shades blades from it and applies ground detail only to the uncovered fraction. Regression still: `VIEWS=full layers/grass/tools/shots.sh`. Also 70 m and 282 m patch octaves and cured/green patches in the canopy. Open: the far hill at ~1 km still reads as a smooth olive slab behind the textured near field.
- 2026-12-11: v12a: the anchor and normal windows are built on a long-lived worker thread and applied when ready (windowed, live replay) or 2 frames later (headless, bench). Grass CPU while walking (live replay, owner flags, L40S pod): p99 0.23 ms, max 0.39 ms; before, the lead measured 21.6 to 30.8 ms spikes every 1 to 2 s. `grass.surface` is now (blade coverage, coverage x direct share, 0, canopy coverage) so blades can be coverage-blended; the footprint prefilter and analytic coverage (STW_GRASS_AA=1) are in progress and off by default. `layers/grass/tools/hitch.sh`, `flicker.sh`, `flicker.py`, `flicker_ref.py` measure CPU and flicker.
- 2026-12-11: v13 (gallery 1110): far floor. Canopy calibrated to the blades at the handoff (was 9 to 11% darker and bluer), patches filtered along the view direction, shrub cover (sagebrush) as a second Boolean layer with shadows from 90 m out, swales from lidar curvature. Canopy-band radiance spread p95/p5 1.3-2.3 to 1.8-2.9 (photo far band 2.3); still smooth from the owner view. Open: resolved shrubs and tussock shadows at 150-500 m need geometry (shrubs layer); wetness drives the canopy only (blade decisions are integer-only, rule 3); shrubs near the camera are missing, so the far mean is darker than the near (rule 4 gap). `tools/spread.py`, `tools/farband.py` measure it.
- 2026-12-12: grass-0003 draft by water-rivers (claude-agent-rivers) for the grass owner, ADR 0033 point 2: no clump roots in a wetted channel. With a river product (`Grass::set_rivers`, the app passes it only with `--rivers`), each anchor build also writes a 256 x 256 mask on the height grid from `stw_water_rivers::Rivers::distance_to_water_m` < 0 (one query skips windows with no channel), bound at 12 as `wet_tex`; `place_cs` drops candidates where the bilinear mask is >= 0.5. Without rivers the mask is zero and placement is unchanged by construction (not measured bit for bit). Big Cottonwood bank view (L40S, 1080p): visible creek pixels 49,390 to 84,674 (+71%); 60 m above +12%. `grass.place` p50 0.170 to 0.168 ms, p99 0.174 to 0.190 ms (one run each, the on run also had the rivers pass; the p99 rise is over the 0.01 ms criterion and needs a repeat). Gallery 1403.
- 2026-12-12: grass-0005 (claude-agent-rock1).
  - (a) The near-black specks with TAA off are lighting-gi's one-ray contact shadow (light.sun_vis 0 on 91% of them; documented as noisy per frame, for TAA to accumulate). They are not grass coverage and not NaN. --no-sun-vis cuts them from 2,793 to 582 px.
  - (b) STW_GRASS_AA=1's wide blades are the v12 count prefilter's 1.5 px floor (area-preserving thinning), not a doubled floor. Leaves narrower than 1.5 px draw at 1.5 px: 1.7x to 17x their species width at 5 to 20 m.
  - Next: WMIN_PX 0.75 trial with flicker.sh before v12 can be the default. Details in the task.

### Lake Blanche trial, 2026-12-12

Proposed ADR 0081. RG8 carries water exclusion and a bank influence.
The latter fades over 4 m of bank elevation and scales up between lake
levels of 1600 and 2400 m. These are June trial assumptions. Blades and
the nearby canopy use the same reduction of height and dry leaf share.
The open-bank camera at 40.606146, -111.692602 shows the change between
runs 07 and 11. Valley grass species still make poor alpine proxies.

### Stem contacts, 2026-12-12

Proposed ADR 0046. GrassFrame receives the same 16 camera-relative stem
contacts as the ground pass. Nearby explicit tufts shrink continuously
as the root approaches wood. The snow field, species and clump count
stay unchanged. Contact fades with the stem list. Blades outside the
footprint can still blow across a trunk.

In the live 1080p blanche-roots clip, the two dark blade tips across
the bark at 10 s in 23 are gone in 25. At frame 499, x 1020..1149 and
y 600..714, the fraction of gray pixels over 30 levels darker than
their Gaussian neighbourhood (sigma 5) fell from 3.66% to 0.58%.
This crop also includes bark relief. Across frames 320..439, tracked
mean absolute difference dropped from 1.371 to 1.349, but jumps over
15 rose from .518% to .524% and p99 remained 11. This fixes visible
intrusion in the test, with no clear improvement to temporal stability.

### 2026-12-12 | Intercepted snow, ADR 0047 (proposed)

Burial still uses local snow depth. The shared plant load bends emerged
culms, broadens caps and changes the light on the top of each stem. Test
with STW_PLANT_SNOW=cycle and --snow. In the 1280 x 720 winter grass crop
(x 90 to 1189, y 300 to 609), RMS residual after a 3 px Gaussian blur was
7.63 luma units in the control, 9.81 in the dark first trial, 8.61 loaded,
7.76 scoured and 8.35 thawing after relighting. This measures contrast
only. Clip 123 shows tilt variation and recovery, with breakup on fine stems.

## Forest study, 2026-12-13

[ADR 0052](../../docs/decisions/0052-forest-floor.md) uses unused profile
addresses 128 and 129 in the private clump buffer for forest plants and
fallen wood when STW_FOREST_FLOOR=1. These use bucket 1 at all near
distances, with their own widths. Reusing the grass leaf count correction
made broad leaves several times too wide. See the [floor trial](../ground-litter/README.md)
for the cameras, L40S costs and remaining limits.

### 2026-12-13. Meadow and bank handoff

ADR 0056 prototype. The old 90 m placement radius extended past the
256-square terrain grid on this slope. Filter blade coverage from 22 to
54 m and compensate with projected residual cover. Anchor soil variation
and wind to the integer lattice. STW_GRASS_AA=0 restores the opaque
diagnostic path. See trees-broadleaf/tools/shore_score.py. The June
altitude response is a regional proxy for delayed curing. Validate it
against other biomes before using it for other seasons.
[Lake Blanche bank reference](https://www.parkcityhikes.com/post/lake-blanche).

### 2026-12-13. Winter contact and gusts

In grove-59 the apparent base still floated. Terrain snow changes the
normal and reflectance without raising the mesh. Solve the first
intersection of the resting quadratic blade with the pack, start the
strip at that parameter, then lower the visible strip by the pack depth.
Keep height in plant space for shading. Bend only the exposed span.
This also anchors one-segment strips. The strongly curved return side
of a drooping leaf still uses the fragment clip.

The existing plant snow wind advects three ECEF waves at 65 percent
of wind speed. Integrate displacement in double precision and reduce
phase at the anchor. Keep the old breeze without storm forcing.
A mathematical sweep of 10,812 crossings gave zero centreline travel
at the cut under gusts, versus 10.26 mm median at bend 0.12 before.
This checks the curve, not pixel motion. Compare grove-59 and 60
at six seconds. Thin tips still break up. Depth is the local observer
estimate, so variable pack depth across the scene remains approximate.

### 2026-12-13. Thin winter stems

Use projected width perpendicular to the stem when preserving subpixel
coverage. Grove 85 at 4.73 s shows fewer gaps along diagonal heads than
82. Both pass the panel test. This is a visual comparison, with no
separate temporal aliasing score yet.

### 2026-12-13. Winter inspection

Grove 103 resolves the sunny and shaded sides of wide culms, with stem
coordinates for weathering and nodes, plus approximate reflected light
from adjacent snow. The near-field resolve checks eight visible samples
for contact. Thin stalks still use integrated cylinder shading. Remaining
problems include straight silhouettes and clean cuts at the surface.

### 2026-12-13. Snow-bed contact

The blade draw samples terrain.snow_bed at the rooted base. Relief changes
the buried fraction. Compression lays the exposed span down and reduces
its response to gusts. The placement pass still writes grass.emergent
before snow displacement. L40S grass.draw p99 increased from 0.0231 ms
in 124 to 0.0242 ms in 138 on the winter walk. See proposed ADR 0062.

### 2026-12-13 | Walk contact (grass-0007, ADR 0062 proposed)

GrassFrame.foot supplies a grounded point even with snow disabled. Recent
positions stay in ECEF. Only stems within six metres check up to 32 contacts.
The exposed stem projects into the walk path, with strongest bending in
the inner 85 mm and a smooth release by 265 mm. Pressure fades over four
seconds or the end of the trail. Packed snow holds directly stamped blades
down longer. Seed stalks resist more than leaves. Young woody plants move
together at the base. This is a lower-leg approximation, without individual
leg animation or large shrub and tree collision.

Replay layers/weather/front/brush-wide.txt at 67 degrees and 30 FPS.
Compare control 157 and 156 at seconds 5 to 9. On a separate, unpaced
1080p L40S walk (148 to 154), grass.draw p99 grew from 0.0242 to
0.0378 ms, total GPU p99 was 9.321 to 9.287 ms, average warmed FPS
79.94 to 76.31, wall p99 15.999 to 16.002 ms. One 35 ms frame.
These are single runs, not a reference-machine Dive result.

### 2026-12-13, valley-view-0024 (review)

The same growth field changes grass stature and curing in explicit tufts and residual coverage. In profiles 0 and 3, empty samples can carry low woody sprays. The first four stems persist across the 14 m bucket boundary. The remaining five fade from 7 to 14 m. The last stems fade to approximate canopy cover from 15 to 36 m. This is an understory approximation. The separate shrubs layer does not share individual root addresses. Check overlap before expanding coverage.

[Walking-height comparisons](../../docs/research/valley-rain-camera.md) measure patch variation. In run 65 the foreground block spread was 14.0 versus 8.5 in run 54. The repeated sawtooth edges on the sprays still read as fern leaves. Snow replay 66 lost one capture.

### 2026-12-13, moving plant colour

Leaf diffuse response now converges on the mean of the two sides edge-on. Broad leaves receive sky on the reverse face, with lower-canopy attenuation applied once. Keep wet substrate, geology and foreground pigment separate during app resolve. See the [west wind crop](../../docs/research/valley-rain-camera.md). Compare the same frame before changing camera exposure. Disabling temporal AA used to reset the cloud field and invalidate lighting comparisons.

### 2026-12-13, roots on slopes and in snow

Nearby grass now samples the clump height grid at each blade foot through vertex binding 1. The correction fades from 8 to 12 m. The first snow crossing extends 3 cm deeper. Woody stems and fallen wood descend by pack depth with the grass. Terrain depth clips them instead of a second height discard that cut stems in midair. Compare [before](../../gallery/2026-12-13/roots-122.jpg) and [after](../../gallery/2026-12-13/roots-124.jpg). The grid still approximates finer relief. West walk L40S grass p99 moved from 1.198 to 1.202 ms.

### 2026-12-13, shared surface wind (weather-0006, review)

Separate the static growth lean from the filtered wind and keep roots fixed. Signed wind displacement replaces incremental integration in the moving anchor basis. Compare [calm](../../gallery/2026-12-13/storm-207.jpg), [east](../../gallery/2026-12-13/storm-208.jpg) and [west](../../gallery/2026-12-13/storm-209.jpg). The initial response build measured 1.203, 1.207 and 1.211 ms grass p99 on L40S at 1080p in calm, dry (13,4) and rain trials. Full GPU p99 was 10.229, 10.339 and 12.575 ms, above the 10 ms target. These trials predate the signed displacement change. See [proposed ADR 0074](../../docs/decisions/0074-surface-wind.md).

### 2026-12-13, terrain wind (weather-0009)

GrassFrame.shelter supplies the projected surface grid from [ADR 0075](../../docs/decisions/0075-terrain-wind.md). Sample once at placement. Store the speed fraction in the low byte of the floating leaf count for moving plants. Fallen stems keep the original radius. The speed fraction affects pressure and flutter amplitude, leaving travel phase and plant identity unchanged. The first western walk measured grass p99 1.211 ms dry and 1.211 ms rainy on L40S.

### 2026-12-13, montane riparian understory (grass-0008)

The near ecology sample at Lake Blanche (40.60505, -111.69223) mixed spruce-fir forest and Rocky Mountain Montane Riparian Systems. The old name match sent every riparian community to basin wildrye. Both Rocky Mountain montane classes now have a distinct ground layer. The [ecology composition table](../ecology/data/composition.csv) lists Carex among the dominant taxa for 11590 and includes CAGE2, PSSP6 and POSE in the production data. [USDA FEIS](https://research.fs.usda.gov/feis/species-reviews/cargey) describes Geyer's sedge understory and evergreen blades. The 55/25/20 mix, 10 clumps per square metre and 0.29 m sedge leaves are visual estimates, not measured plot composition. Basin riparian and saline profiles retain their existing mapping.

The fifth channel sits in the lower half of each ecology texture. This costs 512 KiB across both windows. The near selection and filtered residual canopy read the same profile. At eye height 1.7 m with the wind toward east 12 and south 5 m/s, compare [246](../../gallery/2026-12-13/storm-246.jpg) with [255](../../gallery/2026-12-13/storm-255.jpg). In the second orientation, the fraction of pixels in the upper 540 rows differing from [grass off](../../gallery/2026-12-13/storm-251.jpg) by over 20 luma levels fell from 4.615% in [249](../../gallery/2026-12-13/storm-249.jpg) to 0.015% in [256](../../gallery/2026-12-13/storm-256.jpg). This checks obstruction at this pose only.

The 1080p L40S standing walk in 259 and 260 measured 48.53 and 51.16 FPS. Grass GPU p99 was 1.760 and 1.540 ms. Total GPU p99 was 16.017 and 16.004 ms. One pair on the pod does not establish a speedup or clear the reference gate. The final fallback cleanup in 265 retained 0.015% upper obstruction.

### 2026-12-13, grass-0009

The height window now carries exposed cliff exclusion in the first wet mask channel alongside water. Ramp between up cosines 0.79 and 0.57, using the height sample's own normal. The existing root filter sees the same mask as canopy opacity. The latter fades in camera-relative lattice distance before the edge of the snapped grid. Outside it, the existing ecology and coarse normals still drive background cover. This prevents the ground tint from extending up a steep cliff even where clumps are absent. In the waterfall crop 614 to 624 the count of pixels differing from the no-grass control by more than 32 fell from 7268 to 16. Lake Blanche 632 and 633 retain vegetation, but the earlier tree lighting differs, so this is only a qualitative check.
- 2026-12-14: grass-0007. [Replay](tools/shimmer.sh) measures 18 frames at 0.16 and 0.94 s on the short [path](tools/shimmer.path.toml). Same camera logs, fixed f/8, 2 ms, ISO 100. All clips are 1080p50 output. Scores use lossless luma before gallery compression. The nine-second walk uses automatic exposure and is for viewing.
  - Kept opaque grass. A one-pixel projected-width filter raised lower-band luma bias to +27.14 levels on the hold. Even a 0.15 px filter gave +9.85. Longer TAA history reduced raw frame differences while increasing walking error.
  - The app previously picked one of four pixels at exactly 2:1. With a [linear-light average](../../apps/stw/README.md#1080p-with-four-samples-per-displayed-pixel), ground MAE fell from 13.33 to 11.61 on the hold and 14.29 to 11.92 on the turn. Moving bias changed from -4.89 to -4.12. Blade counts use the same 1080p footprint throughout.
  - Moving ridge / sky band tflick fell from 7.33 / 1.97 to 6.29 / 1.63 versus point sampling. Native 1080p was better there at 4.99 / 1.31. The fixed bands (30-45% and 4-23% of frame height) do not isolate individual surfaces. Terrain detail selection can also change with internal resolution. Keep the default native and recheck against a high-resolution reference before changing it.
- 2026-12-14, valley-view-0033, [proposed ADR 0081 and metrics](../../docs/decisions/0081-millcreek-distance.md). Increase grazing-angle shading variation beyond explicit blades, using the existing filtered placement field and its 17.6 m octave. Density alone gave CV 0.0555. Adding shrub shade changed mean brightness and barely helped. Emphasizing tuft groups kept the mean within 0.42 luma levels. Mean frame change rose from 0.642 to 0.714 in this small crop. The thin dark band still reads flat in places.
- 2026-12-14, valley-view-0032. [Live spring comparison](../../docs/research/natural-valley.md#what-the-images-show) on v4n. Fixed-date native leaf trial raised the green pixel share from 21.3% to 40.6% in the lower 45% under May clouds. Similar tuft heights and smooth soil still stand out. Trial only, seed head seasonality unresolved. M2 unchanged.
- 2026-12-24, swarm grass, [proposed ADR 0096](../../docs/decisions/0096-grass-canopy-direct-share.md). Near ground to 285 m at the bench pose (`bench/grass_views.sh`), [ground](../../gallery/2026-12-25/grass-01-ground.jpg), [walk](../../gallery/2026-12-25/grass-02-walk.jpg), [feet](../../gallery/2026-12-25/grass-03-feet.jpg).
- 2026-12-24, swarm scout-antialias: clumps are drawn far to near (`shaders/order.slang`, `src/order.rs`, `STW_GRASS_ORDER=0` for append order). The append order changed every frame: the same still frame drawn twice differed by 1.6 to 1.7 levels on average, now 0.1 to 0.2 (RTX 4090, TAA off). Near blades drawn first also hid the light of those behind, seen as dark stripes. `tools/shimmer.path.toml` was under the v4 terrain and is now 1.7 m above it: scores made on it since v4 need a rerun. Cost about 0.36 ms at the owner pose (perf, L40S exclusive, one run each): 0.015 for the sort, 0.30 in `grass.draw` from overdraw.
  - The black sticks were forb stems: height fell with radius squared while the size scale reached 2.67, so a stem became a 1 m bar 32 mm wide lying flat. Forbs are now drawn in centimetres.
  - The dark band past 60 m was a clamp. The canopy recovered its optical depth from max(1 - cover, 1e-4), which gave shrubs about half of every grazing ray. It now sums the optical depth itself.
  - Black specks beside stems: the depth there belongs to the blade, so sky and sun visibility were traced from a meaningless normal and applied to the ground share of the pixel.
  - Colours follow measured spectra (optics lane). Canopy and blades read the same leaf transmission.
  - `emergent_clear` runs every frame. Snow reads the same tufts as before; without snow the ground reads them for tuft shade.
  - Second step: canopy fill per profile and the blades' own loss of sun by sun height (audit-continuity) remove the pale strip where blades end at 54 m. From 150 to 600 m the cover closes to the old 0.5, because the sparse fill let the reddish terrain albedo through on Olympus. That is a rule 4 compromise.
  - Black dots beside stems sat at quad spacing: a pixel next to a blade shares its depth quad. The resolve tests the four neighbours.
  - Flicker against a 16-sample reference on `tools/shimmer.path.toml` (`tools/shimmer_quick.sh`, 30 frames): tflick 1.43 before, 1.35 after.
  - Open: light in cloud shade, canopy sagebrush once the sage lane lands, denser old tussock feet, taller closed cover, exclusive timing.
- 2026-12-24, swarm grass, second shift. [Low sun](../../gallery/2026-12-25/grass-09-lowsun.jpg), [snow](../../gallery/2026-12-25/grass-10-snow.jpg).
  - Cost at owner (shared L40S, p50, canopy + draw + place): 3.07 to 2.00 ms; owner-lowsun 3.14 to 2.06, owner-ground 2.38 to 1.49, valley-trees 1.90 to 1.58. Exclusive timing is open.
  - 60 to 70% of `grass.draw` is pixel shading (probe with a constant shade). `straw_fs` serves everything past 20 m: coverage first, light only where something is left, no branches for forbs and wood. A drawn instance is a group of 8 blades.
  - Blades are drawn far to near (`order.slang`, from lanes perf and scout-antialias). They blend by coverage and write depth, so near first cut dark pits into the tufts behind.
  - A thin blade writes depth, so every later lookup by depth is at the blade, not at the ground seen through it. For snow that gave white cones (open seed heads over bare ground). The resolve now takes the snow of the nearest pixel without a blade. Any new pass that adds ground cover from `vis.depth` needs the same care.
- 2026-12-25, cost-grass-canopy. [Same picture](../../gallery/2026-12-25/cost-grass-canopy-vv009.jpg), cheaper `grass.canopy`. RTX PRO 4500, shared, p50 ms, one process with the switch changing every frame, on base f63899a7 (the merged branch with `foliage_gain` was not timed or rendered):

  | view | before | after |
  |---|---|---|
  | owner-ground | 1.165 | 1.064 |
  | owner | 0.539 | 0.469 |
  | vv009 | 0.993 | 0.821 |
  | valley-trees | 0.480 | 0.378 |
  | olympus-air | 0.696 | 0.600 |
  | Dive frame 4900 (bare rock) | 1.078 | 0.048 |

  - The mean leaf (`leaf_mean`) turns 16 azimuths into scalar products and applies pigment once: 0.13 ms at vv009, 0.07 at olympus-air. `mean_leaf_shade` must follow `leaf_shade2`; the test `canopy_mean_leaf_is_the_blades_leaf` compares them.
  - Ground where nothing roots returns before any noise. No steppe floor under full woodland, no wind where only ground is drawn, no canopy behind a near tree, noise taps in one cell share their hashes. A stalk bundle's fragment loop runs 5 times, not 12 (`grass.draw` -0.02 at vv009 and valley-trees).
  - Tried and taken back: reading each ecology window only where it has weight, wetness normals only where used. Nothing measurable at three views.
  - Known difference: where a blade covers 0.5 to 1 of a pixel in front of a near tree, the rest shows bare ground colour, not canopy (the tree would be right).
  - Drawing blades first and the canopy only in the gaps: blades fill 13% (owner-ground), 23% (owner) and 47% (vv009) of the lower half of the picture. Needs a second coverage target; not built.
  - Runs of one binary settle at different brightness (`e_sky` 28.95 to 30.23 at owner, up to 2.2 of 255 in the mean). Compare stills only between runs that agree, or switch inside one process.
- 2026-12-25, swarm grass, seed heads. [Close](../../gallery/2026-12-25/grass-11-seedheads.jpg), [vv009](../../gallery/2026-12-25/grass-12-vv009.jpg). `stalk_cover` draws each spikelet and awn in metres. Sizes: bluebunch spikes 8 to 15 cm by 3 to 8 mm, spikelets 8 to 22 mm, awns to 25 mm ([FNA](https://beta.floranorthamerica.org/Pseudoroegneria_spicata)); needle-and-thread glumes 16 to 35 mm, awns 65 to 225 mm ([FNA](https://floranorthamerica.org/Hesperostipa_comata)); wildrye 10 to 29 cm by 8 to 17 mm ([OregonFlora](https://oregonflora.org/taxa/index.php?taxon=6055)). How far each head nods is an estimate. `ext.z` carries the head type plus 0.4 times how dense the spike is. Heads scale with the stem's per-tuft fade (`headScale`), so stalks that did not flower carry none.
