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

No live engine result, perceptual score, GPU comparison or timing gate yet.
