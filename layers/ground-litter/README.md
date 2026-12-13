# Ground litter

M1, B3 to B5. The goal is to carry the organic horizon down to the
needle and flake scale without baking imagery or losing parallax while
walking. This is an opt-in live study, see [ADR 0052](../../docs/decisions/0052-forest-floor.md).

## Inputs

Use active stem contacts from ADR 0046, terrain shade and its normal,
sun visibility, incident sky, grass and shrub coverage, snow and exposed
rock. The grass pass supplies the near terrain grid, integer candidate
addresses, wet exclusions, daylight, snow and wind. No reference image
is a simulation input.

## Outputs

An analytic reflectance, micro-normal and roughness contribution to
app.surface_resolve before runoff. Near plants and downed wood reuse
grass.draw and its published colour, depth and coverage. No new graph
resource or independent frame budget. Recheck the vegetation and resolve
slices before enabling this path outside a study.

## Field evidence and placement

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

## Test scene

Use the normal Blanche summer tree and terrain data, STW_FOREST_FLOOR=1,
--trees --grass --shrubs --forest --materials analytic --micro --rock
--sky-vis --near-shadows --taa on, 2012-06-25T17:00 UTC. Stand at
40.603650,-111.690800 heading 176, pitch -22 degrees, eye 1.70 m, vertical
FOV 62. The near camera at 40.603611,-111.690829 faces 215 degrees at
-34 degrees and eye 0.62 m, FOV 60. For the walk start at the stand at
-20 degrees, press W from 0.4 to 4.4 seconds, look -9 7 from 4.6 to 6.2
seconds and stop at 7.2 seconds.

## 2026-12-13 comparisons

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
