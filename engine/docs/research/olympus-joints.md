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

The second study allows a different skyline. Keep the survey on disk and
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
