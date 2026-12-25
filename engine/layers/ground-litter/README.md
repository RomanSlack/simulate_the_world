# Ground litter

**The crate `stw-ground-litter` (ADR 0147, proposed) is the current system.** The opt-in study of ADR 0052 (`STW_FOREST_FLOOR=1`) is kept below as history until 0147 is accepted.

## One litter system (2026-12-24)

Give it the plants that stand there. It returns what lies under them.

| File | What |
|---|---|
| `src/shed.rs` | 22 species: leaf shape and size, fresh and old colour, cones, bark, forest type; colour by day of the year |
| `src/loads.rs` | dead wood, twigs, litter depth and seedlings of 10 forest types, measured |
| `src/field.rs` | litter cover, colour, leaf shape per 1.1 m cell, integer sum over the plants, 573 m window |
| `src/place.rs` | logs, stumps, branches, cones, seedlings, stones, burrow mounds, mushrooms |
| `src/mesh.rs` | their shapes, 11 kinds x 3 variants x 3 levels |
| `src/pass.rs` | `litter.cull`, `litter.draw`, field texture and uniform for the ground pass |
| `shaders/litter_floor.slang` | needles, leaves, twigs, trails: a pure function of address, field and footprint |
| `shaders/litter_field.slang` | the same from the field texture; `litter_app.slang` is the resolve's side |

### Inputs and outputs

In: `LitterFrame` (camera, sun and terrain's shade weights, day, snow depth, `plants`) and a `Ground` (height under a lattice address, `None` where nothing may lie). Out: colour, `grass.surface` coverage and depth as ADR 0101, and the litter field for any ground pass.

### Switch it on

On by default with `--trees --grass`, `STW_LITTER=0` turns it off. Logs, stumps and branches come from `deadwood` when it is on (its default); this layer then lays only the rest. A new species: append one row to `SHEDS` with its USDA symbol; `apps/stw/src/litter.rs` finds it by the symbol of its tree. Another ground shader: include `litter_field.slang`, bind `Litter::field_view()` and `Litter::view_buffer()`, call `litter_at()`.

### Measured inputs

US Forest Inventory and Analysis plots, Utah tables from the USFS FIA DataMart, read 2026-12-24, reduced by `tools/fia_loads.py`. Wasatch counties, cottonwood statewide. Means.

| Forest type | Plots | Down logs /ha | m/ha | m3/ha | Litter + duff cm | Seedlings /ha | Live / dead standing over 12.7 cm, /ha |
|---|---:|---:|---:|---:|---:|---:|---:|
| Spruce-fir | 126 | 924 | 2695 | 88.7 | 2.1 + 1.5 | 3044 | 354 / 134 |
| Douglas-fir | 64 | 684 | 1855 | 61.8 | 2.8 + 1.8 | 1866 | 322 / 57 |
| White fir | 38 | 468 | 1284 | 41.8 | 2.7 + 1.5 | 3679 | 319 / 78 |
| Lodgepole | 60 | 837 | 2481 | 84.6 | 1.8 + 1.3 | 4126 | 505 / 253 |
| Aspen | 248 | 852 | 2321 | 48.7 | 1.8 + 1.0 | 3285 | 344 / 81 |
| Cottonwood | 34 | 381 | 1013 | 21.9 | 1.9 + 0.5 | 2136 | 284 / 8 |
| Gambel oak | 244 | 106 | 239 | 2.8 | 2.8 + 0.9 | 14124 | 170 / 29 |
| Bigtooth maple | 95 | 436 | 1096 | 16.4 | 2.6 + 1.1 | 9514 | 324 / 37 |
| Pinyon-juniper | 273 | 107 | 279 | 5.2 | 0.9 + 0.2 | 1286 | 263 / 19 |
| Mountain mahogany | 50 | 100 | 266 | 6.2 | 1.7 + 0.8 | 3885 | 308 / 41 |

Ground cover on the few plots that recorded it (4 to 26 per forest type here): litter and duff 64 to 86%, bare soil 1 to 22%, wood 0.4 to 6%, **moss 0.1 to 1.3%**. Decay classes 3 to 5 (bark gone, sinking in) hold 60 to 85% of log length.

Colours are the measured spectra of the `optics` lane. Not measured, and marked so in the code: rotting needles, red maple leaves, brown rot, length of branch pieces, number of cones, stumps, stones and mushrooms, spacing of trails.

### Checks

Run on a cloud pod (RTX 4090), 2026-12-24.

| Check | Result |
|---|---|
| `tests/inventory.rs`: wood, branches and seedlings per hectare against the plots, five forest types | passes; log count within 2%, log length within 4%, branch wood and seedlings within 2%; log volume 13 to 17% low in the two conifer types, 7 to 21% high in the three broadleaf types |
| Same objects for any plant order and any anchor | passes |
| `tests/floor_gpu.rs`: mean colour and cover from 0.25 to 5,000 units per pixel, limit 5% | passes; worst 4.4%, in a stand with 18% cover |
| Live engine at Blanche, eye height, June, litter off and on | runs; logs, branches, saplings and needles lie on the slope under the trees |
| Live engine under aspens, June and October, and under firs, June, merged base | runs; June keeps its green herbs with leaves between, October lies yellow |
| Review views owner-ground, olympus-air, blanche-golden and fresh-snow, litter off and on | no visible change; mean difference under 1 of 255. They hold little or no litter |

What the floor test found, in order: a mat brighter where there is mat (4 to 43%, the tone used the same noise as the mask), needle strands that lose half their area at 3 units per pixel (`tools/needle_area.py`), and twigs on bare ground missing from the far mean. A fourth: a half-faded leaf was counted as shading itself. All are fixed; dense stands stay within 3% at every distance.

Not measured: GPU cost in an exclusive run, and the reference machine. Shared runs at 1280x720 on an RTX PRO 4500 pod, flying 149 m among firs: `litter` 0.011 ms (p50, highest 0.10 ms) and 0.05 ms more in the resolve (0.258 to 0.310). An earlier p99 of 5 ms was not seen again and most likely came from other jobs on the card: standing still, with nothing rebuilt, the group spikes together with unrelated passes.

### Known limits

- Thin grass blades over needles still take a slight brown tint: the resolve has one colour for blade and ground, so it can only thin both.
- Far grass that the canopy pass paints without blades is covered by litter; near blades are not.
- Shrubs are placed on the GPU and feed nothing, so sagebrush and near oak have no litter.
- Beyond 286 m the floor fades to the terrain's colour.
- Nothing lies in lakes, or in creeks when they are drawn (`--rivers`): `Ground::wet`. Objects cast no sun shadow, only a dark strip under lying wood.
- The needle floor looks paler and sandier in sun than real duff. Its colour is the reasoned one above; it needs a measured spectrum of rotting needles.

## The study of 2026-12-13 (ADR 0052)

M1, B3 to B5. The goal is to carry the organic horizon down to the
needle and flake scale without baking imagery or losing parallax while
walking. This is an opt-in live study, see [ADR 0052](../../docs/decisions/0052-forest-floor.md).

### Inputs

Use active stem contacts from ADR 0046, terrain shade and its normal,
sun visibility, incident sky, grass and shrub coverage, snow and exposed
rock. The grass pass supplies the near terrain grid, integer candidate
addresses, wet exclusions, daylight, snow and wind. No reference image
is a simulation input.

### Outputs

An analytic reflectance, micro-normal and roughness contribution to
app.surface_resolve before runoff. Near plants and downed wood reuse
grass.draw and its published colour, depth and coverage. No new graph
resource or independent frame budget. Recheck the vegetation and resolve
slices before enabling this path outside a study.

Shader modules other layers include. They have no bindings of their own; list each one in the including crate's `build.rs`.

- **`shaders/stand_density.slang`**: `stand_cover(float3 p) -> float`, 0 to 1, how much the ground at `p` (metres, ECEF axes, relative to the camera) belongs to a conifer stand. Smoothstep over the crown count of a 16 m lattice, zero from 96 m out. Used by `apps/stw` (duff in `app.surface_resolve`) and `grass` (where forest floor plants may stand). Before the include, define `DUFF_FRAME` as your constant buffer; it needs `float4 woodland_offset` directly followed by `uint4 woodland[256]`, the layout of `stw_grass::Woodland`, filled by `apps/stw/src/duff.rs`. Only with `STW_FOREST_FLOOR=1` and `STW_FLOOR_DENSITY=1`; otherwise `woodland_offset.w` is 0 and it returns 0. Do not change alone: 16 cells per side, 16 m, 64 counts per crown and the 96 m limit (it keeps the read inside the lattice) must match `duff.rs`. Ownership is split over three places: task ground-litter-0003.
- **`shaders/steppe_floor.slang`**: `steppe_floor(u, origin, fu, soil, thatch, sun) -> SteppeFloor`, the ground between bunchgrass tussocks (section "Steppe floor" below). Used by `grass`'s canopy pass, always on.
- **`shaders/forest_floor.slang`**: `forest_floor(u, origin, fu) -> SteppeFloor`, the ground under aspens and along mountain streams: leaf mould, old leaves, low herbs in their June state. Used by `grass`'s canopy pass where its montane profile (4) has a share, always on. Include `steppe_floor.slang` first. Not the function of the same name in `duff.slang`, which is the opt-in study.

For both floors: `u` is the position and `fu` the pixel footprint, in finest lattice units of about 2.3 mm, `origin` the integer lattice address `u` counts from. `SteppeFloor` holds `rho` (reflectance, linear), `slope` (height per length along the two lattice axes, not east and north: the caller turns it) and `open` (0 to 1, share of light that reaches the pixel). The includer supplies `hash4` and `hashf`. Changing a salt or a lattice shift moves every leaf and stone; changing a colour or cover changes the far mean of the grass canopy too, because the same call serves all distances. `forest_floor` has no test that its near and far means agree, and its cover fractions are estimates by eye.

### Field evidence and placement

* [Mauk and Henderson, Coniferous Forest Habitat Types of Northern Utah,
  figures 15 to 17](https://www.fs.usda.gov/rm/pubs_series/int/gtr/int_gtr170.pdf#page=48).
  The photographs show both upright trees and recumbent broken wood.
  Figure 16 is a Wasatch stand. Figure 17 at 2,740 m is close to the test
  elevation and shows widely separated woody clumps. The herb and low
  shrub cover is variable. Keep deep duff visible in gaps, allow denser
  patches, and preserve the contrast with open talus. These sites are
  regional analogues, not a survey of this exact stand.
* [Utah's Forest Resources 2008 to 2017, table 6](https://www.fs.usda.gov/rm/pubs_series/rmrs/rb/rmrs_rb037.pdf#page=52).
  Statewide fir/spruce/mountain hemlock coarse debris averages 1,379.7
  cubic feet per acre, about 96.5 cubic metres per hectare. Volume peaks
  at 9 to 14.9 inches large-end diameter and decay class 3. This informs
  the **prior**, not a per-frame count. At a level-26 cell edge of about
  0.15 m, one candidate per 1,024 cells gives about 434 per hectare
  before rejection. A 3.5 m tapered bole of radii 0.14 and 0.095 m
  contains about 0.154 cubic metres. Thus these short fragments alone
  underrepresent the statewide load even before water, live stem,
  terrain and habitat exclusions. Retain sparse areas. For a scalable
  solution, calibrate over hectares rather than forcing wood into every
  camera shot. Condition mortality on past stand biomass, disturbance,
  slope and exposure. Transition one persistent tree identity from living
  to snag, break or uprooting, then through decomposition and burial. Use
  observed fall axes where known. Live stem positions alone cannot
  establish year of death or the location of an actual dead tree.
* Close visual checks against [moss and loose needles](https://www.pexels.com/photo/close-up-of-dense-moss-with-fallen-pine-needles-28793793/),
  [dry needles](https://www.pexels.com/photo/close-up-of-autumn-forest-floor-with-pine-needles-29342155/)
  and [scattered cones](https://www.pexels.com/photo/close-up-of-pine-cones-on-forest-floor-36972154/).
  Short overlapping needles, shaded cavities, broken flake edges and
  sprouting tufts are stronger scale cues than uniform gravel. Cone
  scales, seedling recruitment, uprooted root plates, snapped stumps,
  lichen on the shaded side of bark and true twig shadows are further
  checks. No density or site label is inferred from the close photographs.

### Test scene

Use the normal Blanche summer tree and terrain data, STW_FOREST_FLOOR=1,
--trees --grass --shrubs --forest --materials analytic --micro --rock
--sky-vis --near-shadows --taa on, 2012-06-25T17:00 UTC. Stand at
40.603650,-111.690800 heading 176, pitch -22 degrees, eye 1.70 m, vertical
FOV 62. The near camera at 40.603611,-111.690829 faces 215 degrees at
-34 degrees and eye 0.62 m, FOV 60. For the walk start at the stand at
-20 degrees, press W from 0.4 to 4.4 seconds, look -9 7 from 4.6 to 6.2
seconds and stop at 7.2 seconds.

### 2026-12-13 comparisons

The 1280 by 720 low view uses the crop [12,1268) by [98,675). Detail
is the standard deviation in 8-bit luma after subtracting a Gaussian
blur of sigma 1.5 px. This catches a near-camera leaf wall swallowing
the floor. The jagged dark blades in 03 also raised this measure, so
use it alongside an inspection, never as the sole realism objective.

| Study | Detail | Observation |
|---|---:|---|
| 00 | 6.48 | Default pebbles under the tree |
| 01 | 7.56 | Dry fragments and moss, missing parallax |
| 02 | 3.61 | Widened leaves hide the floor |
| 03 | 9.20 | Dark foliage, overly wide blades |
| 04 | 6.77 | Width correction, gaps between real clumps |
| 06 | 6.54 | Wood ends have implausibly regular growth rings |
| 07 | 7.12 | Darker debris with weathered plates, snapped ends and buried bases |

07 also enables highlight protection and the same TAA settings as the
walk. Use the matched off/on walk for cost. The 16 contact limit leaves
the far slope visibly pale in the wide view. Filling it needs the
persistent stand distribution beyond the nearest contacts. The foreground
still needs finer curved outlines on close leaves, less pitting on wood,
support checks along more than three points and a shadow cast by the
whole piece. Excluding wet start, middle and end samples cannot guarantee
exclusion of every narrow stream between them.

### 08 unrecorded 1080p walk, 07 shader

Exclusive pod L40S, 100 ms clock polling, no desktop. The 7.2 s walk
ran with --pace 1000 and --per-pass. Counts exclude the first frame.

| Case | Frames | FPS | Wall p99 ms | Frames over 33.33 ms |
|---|---:|---:|---:|---:|
| Off | 670 | 93.1 | 31.996 | 5 |
| On | 592 | 82.3 | 41.993 | 7 |

The enabled run began drawing at 225 to 390 MHz. With the first 60 frames
excluded, steady P0 2,520 MHz, the GPU p99 changed from 6.471 to 7.711 ms
and wall p99 from 13.003 to 13.997 ms. Grass draw p50 went from 0.001 to
0.601 ms, resolve from 0.189 to 0.296 ms, and downstream terrain micro
from 1.611 to 2.075 ms. This misses the cold 30 fps p99 target and does
not certify the Dive or the reference desktop. App library tests passed
26/26. Grass has no library tests. The 360, 390, 430, 768 and 1024 px
stills are much darker with only 32 warmup frames than the 1280 px
100-frame view. Use equal warmup for future comparisons.

### Persistent stand support, 09 to 11

Use STW_FLOOR_DENSITY=1 with STW_FOREST_FLOOR=1, --trees and --forest.
Observe [ADR 0026](../../docs/decisions/0026-extra-trees-in-the-broadleaf-pass.md)'s applied crown cells in the
public HandoverSlot before Stand consumes them. No second inventory is
parsed. Cells stay in an absolute 3D ECEF grid. The 09 experiment used
8 m spacing with a 48 m support radius. The 10 and 11 candidate uses
16 m spacing and a 96 m radius. Weight deposition is integer and
order-independent. Each consumer gets the same 4,112 byte field through
its frame uniform. The nearest 16 roots still block intersections and
darken collar contact. They no longer determine overall habitat cover.
When the handover is absent, the existing root-local study still runs.

The wide-view crop x [426,893), y [207,350) contains the pale slope
behind the first trunks. Pixels over 200 in 8-bit luma fell from 30.0%
in 09 to 23.6% in 10. Over 230 fell from 2.0% to 0.2%. The slope remains
brighter than nearby shade. These measurements track clipped-looking
ground, they do not establish the true albedo of the real slope.

**Rotation**. In duff-10-turn.mp4, the right mouse button is held while
yaw sweeps at 36 degrees/s for three seconds, pauses and reverses.
Render resolution 1280 by 720, recorded at the recorder default 960 by
540, 30 fps. A local evaluation used contrast-normalized Shi-Tomasi
corners and Lucas-Kanade flow followed by a 1.5 px RANSAC homography.
Ground here means lower-half features. At 1.9 versus 5.9 seconds 98.7%
of 477 tracks agreed with the rotation, median residual 0.16 px. At
2.8 versus 5.0 seconds 99.3% of 421 agreed, median residual 0.14 px.
The cold 0.63 versus 8.33 pair had 84.0% support and 0.51 px median,
with a 2.39 exposure ratio estimated from the aligned foreground.
No obvious ground jumps on the reviewed frames. The test does not rule
out momentary flicker or small contact shifts. Exact grid tests cover
moving the window by one cell and reversing deposition order. App
library tests 28/28 passed, grass has no library tests.

### 11 walk, code 38c21a09

Exclusive pod L40S. Same route and flags as 08. The field is on with
both study switches, off with STW_FOREST_FLOOR=0. No desktop. The
recording is a separate shared-lock run. The first column of timings
includes startup stalls, excluding only frame zero. Clocks were sampled
every 100 ms. Warm values exclude the first 60 frames. Steady-state P0 was 2,520 MHz.

| Case | Frames | FPS | Wall p99 ms | Frames over 33.33 ms | FPS after 60 frames | Warm GPU p99 ms | Warm wall p99 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Off | 669 | 92.9 | 20.997 | 3 | 99.0 | 6.471 | 12.002 |
| On | 573 | 79.6 | 22.998 | 2 | 84.6 | 8.036 | 13.992 |

Median warm grass.draw rose from 0.001 to 0.826 ms, place 0.172 to
0.176 ms and resolve 0.188 to 0.311 ms. The separate terrain_micro.detail
also rose from 1.614 to 2.173 ms. Profile how much of that pass can be
culled under dense vegetation. The new detail meets the 30 fps p99
target on this particular route and pod. The 10 ms reference desktop
Dive gate has not been measured. Early cold stalls in 08 still warrant
investigation. A single run per arm does not establish a robust speedup.

Reviewed native 360, 390, 430, 768 and 1024 px output in 11 alongside
1280 px in 10, all after 100 warmup frames. The earlier exposure mismatch
cleared. Fine bark and leaf patches soften at phone widths, where faceted
edges and the broad green leaf shapes remain evident. The live 11 walk
recorded at 960 by 540 without dropped captures. Bright open ground and
the similarity of adjacent tufts still stand out in direct sun.

## Steppe floor, 2026-12-24

`shaders/steppe_floor.slang` draws the bare ground between bunchgrass tussocks and is included by the grass canopy pass: sealed silt loam, dark biological crust, partial shrinkage cracks, angular chips and straw, on integer lattices of 2.3 mm units. Each stone reads how stony the ground is at its own cell, so it exists whole or not at all. Straw fades by coverage, never by its existence test. Past a 4.5 unit footprint the straw becomes its mean colour. Cover fractions are estimates by eye from the reference photos, not plot data.
