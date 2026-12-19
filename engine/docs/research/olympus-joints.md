# Mount Olympus, west face joint study

2026-12-19 · terrain-0047 · [Owner goal](../goals/landscape-continuity.md) ·
[CPU profile](../../gallery/2026-12-19/01-olympus-profile.png)

## What we are testing

Can two intersecting families of fractures create local cast shadows while
leaving the measured valley-scale mountain intact? Start with the existing
height-page reader. An alternate set of pages gives the CPU height query,
mesh and normal-tile generation a common input. A light pass can only see
the detail its own representation samples.

- The [Utah Geological Survey, Sugar House quadrangle, p. 19](https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-687.pdf#page=23)
  describes resistant quartzite and weaker argillite around Olympus. This
  motivates selective weathering. The map does not determine our joint
  planes, spacings or weathering rates.
- [Paris et al., Modeling Rocky Scenery using Implicit Blocks](https://perso.liris.cnrs.fr/apeytavi/website/publication/hal-04360946/)
  start from fractures in rock and form volumetric blocks. Borrow the shared
  planes. Reserve volumetric reconstruction for undercuts and protrusions
  where one height per location fails.
- [Schott et al., Terrain Amplification using Multi-scale Erosion](https://perso.liris.cnrs.fr/apeytavi/website/publication/hal-04565030/)
  treat drainage across scales as a constraint on added detail. We have
  not implemented hydraulic transport. Check drainage and outlet movement
  before adding large-scale erosion to an already weathered mountain.
- [Wasatch spectrum](05-wasatch-roughness-spectrum.md) found 30% less RMS
  variation at wavelengths of 2 to 4 m in a 1 m product than in the 0.5 m
  product from the same acquisition. A finer grid alone cannot restore this.
  [Earlier Olympus experiments](https://github.com/RomanSlack/simulate_the_world/blob/f69836e6de7f00b9e283edce5156c571653f1381/engine/docs/goals/olympus-four-views.md)
  also found little benefit from reducing the target cell size alone.
  The separate integration branch contains additional rock meshes and a
  material study. This experiment targets main and does not require them.

## Construction

The fixed face-4 window starts at L23 page (3744, 33901), six pages per
axis. Centre about 40.65848 N, 111.77338 W. The grid is skewed, about
403 by 391 m along its axes. Use a surrounding page for interpolation.
Subdivide the same measurements twice with opposing sibling offsets.
The smooth control uses only this prediction.

Evaluate the L25 surface in a fixed local east, north and height frame.
The 5.4 and 3.1 m spacings, normals and cut depths are hypotheses. Integer
plane indices and seed determine centre jitter and strength. Smooth zones
of weakness overlap at joints. Slope gates the effect and local changes
in slope increase it along broken faces. This is a static weathering model.
Steepness alone can mistake forested slopes for rock. No imagery is used.

Subtract the cuts and return their smooth, coarse component to the surface.
This preserves each L23 cell's arithmetic mean. Measure the actual
area-weighted error after encoding. Reduce L25 to L24 so the same cuts
contribute to both. The existing engine may still add procedural octaves
above L25. A separate control isolates the effect of joints from replacing
the old L24 and L25 noise. Compare stock v4 as a third arm in the engine.

The first version kept means but missed the edge by up to 0.599 m. The
outer interpolation stencil sees a different curvature at each resolution.
For every rim vertex, solve for the smallest squared change to the two
outside sample rows that matches L23 Catmull-Rom height. Solve all sides
together so corners agree. This only constrains the data term at grid
vertices. Adjacent v4 pages can still add procedural octaves. Check actual
edge normals, arbitrary positions, fallback and motion in the renderer.

## Measurements

CPU only, local v4. Same-machine repeats produced byte-identical L24 and
L25 files. Source files through L23 are linked unchanged.

| Encoded quantity | L24 | L25 |
|---|---:|---:|
| Pages | 144 | 576 |
| Approximate grid spacing | 51 cm | 26 cm |
| RMS change from smooth control | 2.86 cm | 3.75 cm |
| Max area-weighted parent error | 0.642 mm | 1.002 mm |
| Max shared vertex difference | 0.911 mm | 0.793 mm |
| Max data rim difference against L23 | 0.655 mm | 0.535 mm |
| Samples changing shadow at 5° | 0.641% | 1.061% |
| Samples changing shadow at 20° | 0.324% | 0.545% |

The diagnostic compares binary visibility along the negative j axis
(about 255° azimuth) at cell centres against all preceding heights in
the patch. It omits distant blockers, solar disc width, material, sky and
camera. The selected profile shows L25 column 218 and rows 954 through
1017, selected for visible differences. The table covers the entire patch.

Averaging L25 shadow masks over 32 by 32 cells (about 8 m), mean absolute
change is 0.546 percentage points at 5° and 0.272 at 20°. Recomputing
visibility from the unchanged L23 heights alone gives zero difference.
This is the reason to test directional visibility at distance. See
[Stewart on terrain horizons](https://research.cs.queensu.ca/home/jstewart/papers/tvcg97.html)
and [ADR 0010](../decisions/0010-appearance-prefiltering-contract.md).
Neither the sign nor magnitude establishes visual improvement.

## Reproduce from engine

Use the existing pipeline environment, an installed v4 and fresh output names.
Keep the source and the studies together. The studies link to the source files
and must be regenerated on the pod. Do not copy them as standalone data.

```sh
export CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4
data=${STW_DATA:-/data/stw}
py=$data/.venv/bin/python
tools=layers/terrain/tools
root=$data/derived/terrain
nice -n 19 "$py" -m pytest -q "$tools/test_olympus_joints.py"
nice -n 19 "$py" "$tools/olympus_joints.py" "$root/0047-smooth" --control
nice -n 19 "$py" "$tools/olympus_joints.py" "$root/0047-rock"
nice -n 19 "$py" "$tools/test_olympus_joints.py" "$root/0047-smooth" "$root/0047-rock"
```

Set `STW_TERRAIN_PAGES` to one directory per launch, or unset for stock.
Use the same camera pose in ECEF for A/B. A stand at fixed height above
the ground moves when geometry changes. Start with a close oblique over
the centre and cross all four edges at low altitude. Inspect near shadows,
depth, contact and normal tiles. Repeat with grass and rock materials on.
Use the [Olympus protocol](../goals/olympus-vv014.md) as the distant control.
Check paired cold and warm flights in both directions, including two sun
angles, before deciding whether to expand the patch. Measure p99 separately.

## Regenerating the mountain

The second study (18fe7ecd) allows a different skyline. Keep the survey on disk and
replace height pages for a single launch. The measured pyramid used by this
build ends at L23. Reject a second overlay or previously refined input.

1. On steep slopes, intersect two joint families and a dipping bed family
   with the smoothed hill. Weaker intersections retreat faster. Subtract
   the local 12-cell mean retreat so resistant ribs stand out. Ease the
   exposed surface toward inclined ledges, with less terracing in broken rock.
2. Relax oversteep edges six times. Move equal and opposite height increments
   between neighbouring samples above a rise/run of 2. This is a short
   thermal erosion model on a local grid. It conserves the sum of the sample
   heights during transport. It does not simulate water flow, sediment
   volumes on the ellipsoid or detached blocks.
3. Fade changes at the boundary and propagate area-weighted deltas from
   L23 into L22 through L17. Stop below L17 when the residual drops under
   0.001 times the nominal spacing in metres. Borders get the same changes
   as interiors before quantization. Grow L24 and L25 from the new L23.
4. Each index row can name an optional `overlay` of complete replacement
   pages. PageStore requires existing keys at the same level and swaps the
   samples in a private mapping, including the quantization parameters and
   bounds in memory. Both read paths see the same data. Tools reading the
   base file directly need to resolve the overlay too. Checkpoints from
   measured terrain are omitted. An alternate directory adds about 7 MiB.

The slopes and spacing are study parameters. The basis, phase origin and
rim are local to this window. Global generation still needs consistent
plane coordinates, erosion halos and a shared surface for vegetation,
exposure, contact and lighting. The stock launch remains unchanged.

### Replay and compare

Use the setup above. The CLI requires fresh output directories.

```sh
nice -n 19 "$py" "$tools/olympus_formations.py" "$root/v4" "$root/0047-fall"
nice -n 19 "$py" "$tools/test_olympus_joints.py" "$root/0047-rock" "$root/0047-fall"
```

The score reads both sparse and base pages. Local v4 results for L25
compared with the conservative joint study follow. Shadow values use the
same CPU horizon test as above.

| Measurement | Fine joints | Tilted beds | With rockfall |
|---|---:|---:|---:|
| L23 cells steeper than 75° | 2.535% | 2.232% | 1.069% |
| Local shadow cover at 5° | 38.83% | 43.66% | 41.06% |
| Local shadow cover at 20° | 27.93% | 29.52% | 28.37% |
| Changed shadow samples at 5° | control | 9.52% | 8.54% |
| Changed shadow samples at 20° | control | 4.91% | 4.56% |

The transport pass reduced spikes but softened some ledges. After transport
the largest L23 changes were -13.31 and +8.09 m. L25 RMS change was
1.105 m. Largest decoded child-to-parent errors from L18 through L25, in
mm, were 20.28, 16.56, 11.75, 8.01, 5.42, 3.90, 1.56 and 1.01.
The L24/L25 maximum shared vertex and outer rim errors were each under
1 mm for the data contribution. This does not bound the live shader error.

### Live L40S study

[Gallery and controls](../../gallery/2026-12-19/index.md). The pod had
v4n available. Rebuild against that directory for both studies there.
The final camera chooses a cleft with a large change. It is a selected
example. At frame 900 the rockfall pose reads 10.745 m above ground,
1,648 L25 tiles and no fallback after 400 held frames. Earlier cameras
in the gallery used the paths recorded in the captions.

```sh
export STW_TERRAIN_PAGES=/tmp/0047-forms3 STW_ROCK_FLAT=1 STW_QZ_OFF=12
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" --headless \
  --path layers/terrain/tools/olympus-wall.path.toml --size 1280x720 \
  --target-px 1.5 --debug-levels --warm 400 --shots 0,300,600,800,900 \
  --shots-dir out/olympus --no-hud --rock --materials analytic \
  --near-shadows --sky-vis --taa on --utc 2012-06-26T01:40 \
  --aod 0.05 --response dorf --wb d65 --no-vignetting --look agx --forest
```

Repeat at 00:55 UTC. These are matched late-day views. The material
switches reduce distracting mask effects in both arms. The stock rock
material still paints bands across several faces. The near view still
reads as stretched smooth rock. No photo score or sunrise test yet.

### Motion checks

For the 19 and 20 clips hold the first camera for 2 s in a separate fly
segment with a velocity break, shift the flight key times by 2 s, then
run once with step 1, record at 100 fps and save frame stats. Trim the
hold and retain every other frame for 50 fps playback. Count frames with
a positive `near_fallback` from path frame 200 through 2000 inclusive.

| Warm approach and retreat | Near fallback frames | Max near fallback | Frames capped |
|---|---:|---:|---:|
| Measured v4n, 1.5 px | 335 / 1801 | 179 | 0 |
| Regenerated, 1.5 px | 319 / 1801 | 159 | 0 |
| Regenerated, 2.25 px | 193 / 1801 | 95 | 0 |

A fallback count does not measure visible holes. Black gaps appear around
8.5 s at 1.5 px. The same sampled frame looks cleaner at 2.25 px. At
0.65 px even the settled frames showed gaps and about 10k fallback tiles.
Do not adopt a new default from this. Inspect edge stitching and which
ancestors cover missing leaves under motion. The cold 25 Hz captures use
step 4 and cannot isolate the effect of loading from path rate.

Two exclusive L40S terrain quick runs passed pose and repeatability checks
on all three paths. Both rejected timing with clock_never_warm and
clock_not_ok and warned cpu_loaded. Desktop usage unknown. These generic
paths do not measure frame cost on this wall. No reference gate yet.

## Last metres, L26 and moving gaps

The owner rejected the earlier close appearance. Trial 95c8afb3 cut
angular joints at L26, roughly 13 cm horizontally. Continuous parallel
cuts made a repeated grid at 116 m. Trial 49bc24da uses 3D variations in
resistance to bend and interrupt the cuts. A joint can lower a whole L23
cell. Regenerate L25 through L23 by successive restriction before
propagating the displacement upward. L16 changed in this run. The
original L23 tool and joint control remain available.

On the v4n patch, maximum decoded L24, L25 and L26 parent errors were
1.617, 1.003 and 0.777 mm. The worst shared and outer vertex errors over
those levels were 0.982 and 0.966 mm. The largest parent mismatch from
L17 to L23 was 21.49 mm. For L26 the comparison predicts a smooth child
from the L25 joint control. The new surface differed by 1.136 m RMS,
and 10.46% of the CPU shadow samples changed at 5°. L26 supplies heights
to the terrain and normal tiles. At higher vertex levels the engine still
adds procedural detail.

### Loading

The temporary surface used for missing nearby tiles is pushed below the
eye (terrain-0020). At a cliff this may lower an actual wall. Leave that
safety rule intact. Request children of visible leaves shortly before the
projected size crosses the split threshold, using the level V+1 page
already probed by terrain-0026 when present. The integration branch
(f69836e6) tried early requests at walking distance below page resolution.
This experiment also handles the transition between measured page levels.

On the wall path with a 2 s hold, 100 steps/s, 1280x720 and 2.25 px,
count path frames 200 through 2000. The band is the fraction of the split
threshold at which requests start. Counts are from single L40S runs.

| Preload band | Frames with near fallback | Peak near fallback | Frames with any fallback | Mean generated per frame | Frames with eviction |
|---|---:|---:|---:|---:|---:|
| Off | 197 | 324 | 901 | 55.54 | 0 |
| 82% | 0 | 0 | 1768 | 69.00 | 18 |
| 93% | 2 | 1 | 893 | 57.13 | 0 |
| 90% | 0 | 0 | 893 | 58.12 | 0 |

Keep 90% opt-in. No capped frames or overflows in these four trials.
The additional generation and residency count against the budget. These
counts do not measure holes elsewhere or prove perceptual continuity.

### Appearance

The long dark scratches were partly in the previous material. Vertical
streaks also appeared with the rock material disabled. The optional slope
filter reduces horizontal height noise below L26 by 1/(1+4 slope²) on
both CPU and GPU. This reduces stretching along steep faces. The finer
grain and chip response in geology uses the 3D planet-fixed lattice and
the existing terrain normal. The measured map and coverage model do not
yet follow the new geometry. [Proposed ADR 0084](../decisions/0084-olympus-weathered-rock.md).

At the end of the close approach (frame 600, 01:40 UTC), convert the
settled JPEG to 8-bit luma, blur with a Gaussian of sigma 1 pixel and
divide the horizontal RMS gradient by the vertical RMS gradient. The
original response on the new L26 geometry measured 2.88. Finer grain
measured 1.99, adding the slope filter gave 1.69 and the broken edges
gave 1.67. This is a directional diagnostic. A lower ratio can also be
caused by horizontal lines. It is not a realism score.

The 2.25 px recordings use 2012-06-26 00:55 UTC. In the close recording,
18 frames initially used stale data for at least one nearby draw. All 18
were in the first 1.54 s of motion. Missing near nodes stayed at zero.
An early request for an absent child cannot refresh an already resident
child built from an older page. A trial that also stamped and requested
these children stalled at graph frame 24 on a cold start. Reverted.
The last sample reported overflow 2 and 4,748 stale draws. The cause is
unconfirmed. Both quick layer runs at ab329317 repeated all three paths
but failed the L40S clock checks. CPU load was high. Desktop use unknown.

### Replay current build

The earlier formation table describes commit 18fe7ecd. For the current
study use a fresh output and run the following from engine in the remote
environment. The source on the L40S is v4n. Run the same command with
the close path and frames 200,400,600. To reproduce the sunset comparison,
switch only the UTC value to 2012-06-26T01:40.

```sh
p=$STW_DATA/derived/terrain
py=/workspace/venv-pipe/bin/python
tools=layers/terrain/tools
nice -n 19 "$py" -B "$tools/olympus_formations.py" "$p/v4n" "$p/0047-rebuild"
export STW_TERRAIN_PAGES="$p/0047-rebuild"
export STW_TERRAIN_PRELOAD_SPLITS=1 STW_TERRAIN_SLOPE_FILTER=1
export STW_QZ_WEATHERED=1 STW_ROCK_FLAT=1 STW_QZ_OFF=190
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" --headless \
  --path "$tools/olympus-wall.path.toml" --size 1920x1080 --target-px 2.25 \
  --debug-levels --warm 250 --shots 600,900 --shots-dir out/olympus-wall \
  --no-hud --rock --materials analytic --near-shadows --sky-vis --taa on \
  --utc 2012-06-26T00:55 --aod 0.05 --response dorf --wb d65 \
  --no-vignetting --look agx --forest
```

The 720p settled stills use 1.5 px and 400 warm frames. Movies use 720p,
a 2 s hold and the same cadence as clips 19 and 20 above. For numerical
comparisons use the original joint-only output as the first argument to
test_olympus_joints.py and the L26 study as the second. Build both on
the same measured source. Do not mix the older v4 control with v4n.

### Shelf placement

Compare the terrain at 15508f10 and bdbc94bb. Both use the reduced
mid-scale bump and tilted 25 cm mineral facets in geology. At 01:40 UTC
the gradient ratio fell from 1.67 to 1.60 on the same close shot. A trial
with patchy weathering alone scored 1.59 but made the cliff cloudy.
Enabling the existing global micro talus recipe left the wall streaks
and spread grains onto steep slopes. Leave that pass off for these trials.

The new L26 data clips local points that rise above all four axial
neighbours four cells away, allowing 24 cm of relief. It then generates
two sets of tilted block caps on an 8 and 16 cell lattice. Integer hashes
pick offsets, dimensions and rotation. A smoothed slope limits exposed
height and the steepest nearby terrain within a 65 by 65 cell square
provides a proxy for the supply of rock. This is a placement heuristic.
It adds volume, has no transport or collision solver and cannot leave
space underneath a block. The previous thermal pass conserves height
separately. Both stages run before the coarser pages are reconstructed.

| Decoded v4n patch | Before | With shelf blocks |
|---|---:|---:|
| Samples over 40 cm above all four neighbours four cells away | 28 | 0 |
| Maximum excess in this check | 695 mm | 382 mm |
| L26 parent error, max | 0.777 mm | 0.777 mm |
| L26 rim error, max | 0.836 mm | 0.764 mm |
| L26 CPU shadow samples changed from the joint control at 5° | 10.46% | 13.32% |

1,070,763 of 9,437,184 cells rose over 10 cm. Maximum added height
was 1.041 m. These are cells, not counts of boulders. The peak check
misses narrow ridges, stretched shading and cliffs. Do not treat it as
evidence that the spire appearance has gone away.

[Gallery 51 and 52](../../gallery/2026-12-19/index.md) use
`olympus-shelf.path.toml`. The camera is deliberately over the strongest
24 by 24 cell mean uplift within 25 m of the close turnaround, sampled
every eight cells. This is a stress case. The original wall path has
much less change near its turnaround. The shelf stills use frames
0,200,400, 1280 by 720, 1.5 px and 240 warm frames. Movie 52 uses 2.25 px,
step 2 and 50 fps playback. It starts cold. Near fallback affected 18
of 401 recorded frames, near missing 7, overflow 3 and capping 1.
All were in the first 0.52 s. No evictions or guard violations.
Films 45 are the previous geometry and material at ab329317.

Current pod directories under `$STW_DATA/derived/terrain` are
`olympus-0047-forms5` (before blocks) and `olympus-0047-forms6` (after).
The replay command above builds forms6 with current sources. Rebuild
the older overlay with 15508f10 in a separate output for comparison.
The selected shelf has visible contact shadows but the blocks merge
into soft ground. Next test independent rigid fragments in terrain-micro
using stable terrain support at the fragment centre. Check exposed
undersides, motion and silhouette on the original wall and an unselected
ledge before extending coverage.

## Return to Millcreek

The [owner view](../goals/valley-view.md) at 40.701214, -111.858794
looks south at 156° with 2° pitch and 40° vertical field of view.
The earlier close study is at 123.16° from that eye, 8.67 km away
on the left edge. Its 400 m width subtends about 2.6°. Keep the camera
fixed. Include Twin Peaks and Lone Peak when testing the wide frame.

The valley experiment runs independently of the close study. Starting
from measured L21 (roughly 4 m), separate ribs from surrounding slopes
with Gaussian widths of 1.25, 6 and 18 cells. Limit height change in each
band. The second trial adds two families of interrupted cuts, spaced
80 and 115 m, that bend with the rock. Weight them toward local
depressions. Taper on gentle ground, below the mountain and at the
edge of each patch. Apply the displacement to the existing relief at
L22 and L23 using conservative subdivision. Average toward the distant
levels by cell area. Overlapping coarse pages accumulate all changes
before quantization. The three windows are separate and do not cover
the whole range. No camera-distance switch, new exposure map or default
change. Combining the close and valley studies would require rebuilding
the close levels on this new surface.

### Screening results

[Gallery 53 and 54](../../gallery/2026-12-19/index.md). The [existing
mountain benchmark](../goals/valley-mountains-vv009.md) scores final
images. The following is a cheaper candidate test. At the archived
photo poses sample every fourth pixel of the stored depth and region
masks. Keep complete 17 by 17 neighbourhoods in the interior of a patch.
Measure the contrast of 5 versus 17 sample box means relative to mean
linear luminance, approximating the 16 to 64 px band. Use as-shot photos.
Compare the photo to the archived engine output for the target ratio.
Separately compare positive normal dot sun on changed and unchanged
terrain at the same approximate hit positions. The direct-light ratio
omits atmospheric and material response, vegetation, cast shadows and
changes in visibility. It is a guide to which variant to render first.
Differences below a few percent are not meaningful evidence of a match.

| Location | Samples | Photo / archive | Ribs 0.64 | Ribs and cuts 0.64 |
|---|---:|---:|---:|---:|
| Olympus, vv014 | 74,890 | 1.206 | 1.153 | 1.205 |
| West Jordan, vv001 | 19,177 | 1.150 | 1.124 | 1.150 |
| Draper, vv009 | 362 | 0.874 | 1.095 | 1.116 |

Both Olympus views informed the choice of strength. They are not
independent validation. The restricted Twin Peaks sample moves in the
wrong direction. Leave that mountain and unscored Lone Peak alone in
the first candidate. Check the entire frame before adopting any change.
The archived Olympus image also has many dark tree specks where the
photo has broad pale walls and continuous shaded gullies. Verify tree
cover and actual shadow placement separately from contrast.

The skyline diagnostic projects the L21 samples of each window separately
to columns at 1920 by 1080 using the Millcreek camera. It includes a
spherical curvature correction, excludes foreground occlusion and uses
a local tangent plane for each window. With cuts at strength 0.6 the
peak projected shifts at Olympus, Twin Peaks and Lone Peak were 2.28,
0.76 and 0.61 px. At 1.2 they reached 3.85, 1.52 and 1.21 px. At 0.6
small v4 page checks at the three centres (two L21 pages per side)
gave a worst shared edge mismatch of 4.57 mm and a worst change in
parent mismatch of 3.59 mm across L21 through L23.

### Check the finer band before choosing a strength

The first cut at 0.64 matched the broader band on both Olympus views
but made the west face too busy in the direct-light estimate. Add a
second comparison using 3 and 9 sample box means (roughly 8 to 32 px).
The output arrays list the finer band first. Weight both bands and both
Olympus views equally.

| View and band | Photo / archive | Cuts 0.64 | Filtered cuts 0.90 |
|---|---:|---:|---:|
| West face, fine | 1.015 | 1.180 | 1.093 |
| West face, broad | 1.206 | 1.205 | 1.160 |
| West Jordan, fine | 1.207 | 1.194 | 1.161 |
| West Jordan, broad | 1.150 | 1.150 | 1.165 |
| RMS error across four ratios | | 0.0830 | 0.0514 |

The broad option filters only the added displacement with a Gaussian
of sigma two L21 cells (about 8 m) after the slope and elevation mask.
Restore quiet ground before fading out the boundary. Filtering before
that mask yielded 0.0548 at 0.90. Neither ordering solves the fine
overshoot. The west face loses some broad contrast and West Jordan
loses some fine contrast. Render the original survey and both candidates
before picking one. Both views were used for fitting.

In the isolated Millcreek projection, the Olympus ridge moved 0.705 px
RMS and 2.377 px peak with 0.64. With the filtered 0.90 it moved 0.898 px
RMS and 2.596 px peak. Max absolute height change across the Olympus
window dropped from 18.28 to 16.68 m. The small v4 centre checks across
three mountains with filtering reached 5.08 mm at shared edges and
4.05 mm in parent delta mismatch. These are offline checks only.

### Which light should expose the cuts?

Use the lowest sun first. On the fixed vv014 terrain hits above,
take every eighth point in raster order (9,362). From each L21
surface, sample bilinear heights along the solar azimuth at 4 m
intervals to 200 m. Count a local obstruction if any height exceeds
the sun ray by more than 0.5 m. This includes self-shade. It excludes
distant casters, vegetation, changes in which surfaces the camera sees
and all engine filtering. It cannot tell us how the shaded area looks.

| UTC | Sun elevation | Survey | Cuts 0.64 | Filtered 0.90 |
|---|---:|---:|---:|---:|
| 2012-06-25 21:00 | 64.37° | 0.33% | 0.56% | 0.54% |
| Photo, 2008-06-12 00:52 | 21.23° | 3.02% | 4.95% | 5.07% |
| 2012-06-26 01:45 | 12.26° | 3.49% | 5.69% | 5.70% |
| 2012-06-26 02:30 | 4.46° | 3.89% | 6.17% | 6.21% |

Starting at the fourth point with 2 m spacing and a 1 m threshold,
the last row becomes 3.77%, 6.38%, 6.33%. The two changes are too
close to rank by shadow area. Check actual gully shapes in the live
image. In West Jordan, the ratio of horizontal to vertical gradient
standard deviations after a 5 px Gaussian rose by only 3.5% for the
filtered variant in the light estimate. The photo exceeds the archive
by 25.1% on that measure. Matching contrast alone can hide this gap.

### Replay

From engine with the pipeline environment and the archived pairs on disk,
save each comparison separately. The reference data stays out of the engine.

```sh
for v in vv014 vv001 vv009; do
  nice -n 19 /data/stw/.venv/bin/python -B layers/terrain/tools/wasatch_response.py "$v" >"out/$v-valley.jsonl"
done
```

On the render host under tools/remote, generate into a fresh directory.
Use the same base for both sides of each comparison. Omit the peak
argument for all three windows, omit the joints flag for the ribs alone.

```sh
p=$STW_DATA/derived/terrain
test -f "$p/valley-064/index.json" || /workspace/venv-pipe/bin/python -B \
  layers/terrain/tools/wasatch_valley.py "$p/v4n" "$p/valley-064" \
  --strength 0.64 --joints --peak olympus
test -f "$p/valley-broad-090/index.json" || /workspace/venv-pipe/bin/python -B \
  layers/terrain/tools/wasatch_valley.py "$p/v4n" "$p/valley-broad-090" \
  --strength 0.9 --joints --broad --peak olympus
for arm in v4n valley-064 valley-broad-090; do
  export STW_TERRAIN_PAGES="$p/$arm"
  for utc in 2012-06-26T02:30 2012-06-26T01:45 2012-06-25T21:00; do
    dir="out/valley/$arm/$utc"
    mkdir -p "$dir"
    test -s "$dir/shot-00000.ppm" || tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" \
      --headless --stand 40.701214,-111.858794,156,2 --fov 40 --eye 1.7 \
      --size 1920x1080 --utc "$utc" --clouds --trees --grass --materials analytic \
      --forest --rock --warm 400 --shots 0 --shots-dir "$dir" --no-hud
  done
  bench/mountains/render.sh vv014 "out/valley/$arm/vv014"
done
```

## Live valley comparisons on the RTX 4070 SUPER

[Gallery, 55 onward](../../gallery/2026-12-19/index.md). Owner authorised
the desktop. Used the v4 survey for every pair and a release build of
apps/stw. Same June or July seasonal albedo within a pair. The cloud
snapshot for the 21:00 UTC pair is the 2012-06-25T21 boundary layer
snapshot. The next UTC day's early hours use the engine fallback
2012-06-25T18. Same fallback within each pair. The photograph poses
use the mountain benchmark settings, including their aerosol values,
without clouds. These shared-lock shots establish no timing result.

### Where to regenerate

Unproject every other column and row of frame 58's depth with the
inverse camera-relative matrix, add the ECEF eye, convert to geodetic
coordinates and address the L21 pages. Of 27,591 hits above 1,800 m
and below 4,000 m, the three original squares contained 29.98%.
The Twin Peaks window alone contained 5.45%. Many visible ridges are
west of the summit. The `--front` squares cover 66.85% (31.50% in
the revised Twin Peaks square). These include the quiet ground and
fade bands. The generator uses fixed Earth addresses regardless of
where the viewer goes. No camera data enters generation.

At the original Millcreek heading, 4.39% of those high-ground samples
changed by at least 10 codes in any RGB channel in the 01:45 UTC
1.30 cut frame against v4, up from 1.74% at strength 0.64. At 21:00 UTC
the 1.30 result was 8.37%. This measures visibility of the edit only.
It remains subtle at the original 40 degree vertical FOV.

### What the camera sees

Whole benchmark region, `bench/mountains/score.py`. The two middle
columns are linear luminance band contrast. The last column measures
correlation with the photo for the broad band. Both cameras informed
the earlier offline screening. These are fitting results.

| Camera and terrain | 4 to 16 px | 16 to 64 px | Broad correlation |
|---|---:|---:|---:|
| Olympus photo | 0.3406 | 0.2981 | |
| Survey | 0.3112 | 0.2528 | 0.2076 |
| Original window, filtered 0.90 | 0.3144 | 0.2656 | 0.2649 |
| Original window, cuts 0.64 | 0.3159 | 0.2728 | 0.2668 |
| West slopes, cuts 0.64 | 0.3159 | 0.2725 | 0.2662 |
| West slopes, ribs alone 1.30 | 0.3189 | 0.2807 | 0.2721 |
| West slopes, cuts 1.30 | 0.3204 | 0.2898 | 0.2717 |
| Same at 2.25 px | 0.3187 | 0.2886 | 0.2698 |
| West Jordan photo | 0.1139 | 0.1064 | |
| Survey | 0.0725 | 0.0722 | 0.2356 |
| West slopes, cuts 0.64 | 0.0745 | 0.0731 | 0.2232 |
| West slopes, ribs alone 1.30 | 0.0756 | 0.0735 | 0.2035 |
| West slopes, cuts 1.30 | 0.0765 | 0.0737 | 0.1998 |

The full west face scores favour stronger, unfiltered cuts over the
offline fit. In the archived vv014 region mask, the share of pixels
with four-frame mean sun visibility below 0.5 grew from 2.98% to 5.37%.
The fine correlation fell from 0.0263 to 0.0157 and both bands lost
alignment at West Jordan. The strong cut also raises the exposure-matched
median luminance ratio on Olympus from 1.12 to 1.14. Keep this as an
opt-in comparison. Examine the placement of vegetation and the visibility
of rock in haze before increasing displacement further.

The 2.25 px target drew 72,620 clusters on Olympus versus 22,832
at 4 px, with slightly worse broad contrast. On Millcreek the counts
were 25,659 and 8,187. Keep the original 4 px target. The comparison
uses static shots after 400 warm frames. Moving transitions and the
10 ms gate remain untested in the valley study.

For three new overlays, checked five two-page-wide L21 squares at
the three centres, the contact at (949, 8476) and the outside boundary
at (927, 8475). Across L21 through L23 the maximum decoded shared edge
mismatch was 4.752 mm. Maximum disagreement between a parent offset
and its four-child mean was 3.651 mm.

### Reproduce the live comparison

Use the replay loop above with the desktop survey `v4`. On the normal
render host use the same source for both arms. From engine, under the
usual low-priority job settings, the following commands generate the
1.30 overlays. Use the environment's pipeline Python as `STW_PY` and
an empty destination under `VALLEY_ROOT`. Reruns reuse each manifest.

```sh
for mode in ridge strong; do
  opts=()
  if [ "$mode" = strong ]; then opts=(--joints); fi
  dst="$VALLEY_ROOT/olympus-0047-valley-$mode"
  test -f "$dst/index.json" || "$STW_PY" -B layers/terrain/tools/wasatch_valley.py \
    "$STW_DATA/derived/terrain/v4" "$dst" --front --strength 1.3 "${opts[@]}"
done
```

Set `STW_TERRAIN_PAGES` to that destination. Use `--strength 0.64`
with `--front --joints` for the milder comparison in a separate directory.
For shots 75 and 76 only, use `--stand 40.701214,-111.858794,133,6.2
--eye 1.7 --fov 15 --utc 2012-06-26T00:55` in the same Millcreek
command. For photo comparisons use vv014 and vv001 in the existing
mountain benchmark. Use `STW_DUMP_LIGHT=4` for the sun visibility and
camera buffers. Full precision scores are computed on the PPMs before
JPEG encoding.
