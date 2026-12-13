# Water and cloud review, 2026-12-13

Trials from apps/stw on L40S. References are evaluation only. The source
of the water shader inputs and frame ordering is [ADR 0055](../decisions/0055-water-sky.md).

## Sky reflected in Lake Blanche

Use the Sundial path and forcing in [snow-storm-0007](snow-storm-0007.md),
STW_LAKES_SCENE=1, STW_CLOUDS_SETTINGS=thick=1,sun=7,vbase=0.38,diffk=0.18.
The broken sky had gray cloud to the left of the summit and a blue gap to
its right. Compare two 45 by 12 patches at (202,345) and (395,345) after
scaling to 640 by 360. Sample at 4 Hz, excluding the first second and last
three samples. Use median right minus left of (blue minus red) divided by
the sum of RGB, using the mean encoded colour of each patch. This tests
whether an opening appears in the correct direction. It is not a colour
accuracy score.

| Replay | Broken gap separation | Overcast separation |
|---|---:|---:|
| winter 11, clear lookup | 0.0814 | unmeasured |
| water-sky 01 and 02, angular grid | 0.0674 | 0.0054 |
| water-sky 03 and 04, grid plus visible directions | 0.3141 | 0.0044 |

The grid alone lowered excess blue in the left patch from 0.342 to 0.094,
but softened the opening too. The visible sky sample retained blue on the
right at 0.440 and reduced the left to 0.123. Limitations include parallax
of low clouds, one directional sample per wave lobe, and the age of a saved
ridge when the camera faces down.

## Rapid flow

Compare runoff 39, 41 and 43 with the same Big Cottonwood flythrough.
The July 2008 [Big Cottonwood photo](https://www.flickr.com/photos/7881775@N06/2670138042)
shows shallow amber water with pale streaks in the broken flow. The
[rocky stream clip](https://www.pexels.com/video/small-stream-of-water-flowing-between-rocks-10972801/)
shows a darker thread between wakes. Two other local reference images have
strong motion blur, which makes them poor targets for instantaneous foam
coverage. See the [motion study](water-motion-0013.md).

[Terrill et al.](https://airsea.ucsd.edu/wp-content/uploads/sites/10/2019/06/2001_Terrill_et_al-Journal_of_Geophysical_Research__Oceans_vol_106.pdf)
describe optical scattering by entrained bubbles in breaking ocean waves.
Only the mechanism transfers here. Extinction, residence time, layer depth
and scattering colour are trial parameters. Estimate entrainment from
local breaking and two upstream samples of the static obstacle wake, using
the local velocity and depth. Advected boils vary its opacity. This is
a bounded optical approximation. No particle history or transport of gas
mass. Suspended mineral load remains a separate contribution.

At 4 Hz, 640 by 360, same time trim, x 122 to 497 and y 217 to 314,
the fraction with mean RGB above 170 changed from 7.9% to 16.4% to 8.2%.
The median changed from 124.7 to 143.7 to 125.7. 41 washed out most
of the foreground. 43 limits the effect to stronger wakes. 42 and 44 are
synthetic overcast comparisons. Brightness includes gravel and glare,
so this is a washout check, not a segmentation of foam. Banks in the
render are still much more exposed than in the shaded June photograph.

## Tilt and waves

Run layers/water-lakes/tools/sky-tilt.path.toml at the same June time,
without STW_SNOW_EVENT. STW_LAKES_WIND=1.6,0.8 for trials 06 to 08,
4.5,2.2 for 09. The sun and sky clock run at 1x. During a tilt, 06
revealed a dark shelf below the reflection. The saved ridge had been
copied from dry HDR before sky composition. In 07 the capture follows
the cloud composite, with metadata from the same frame. Black sky pixels
were eliminated and the held tilt no longer showed the shelf.

Take 0.6 s from 5.2 s in the 1280 by 720 clips, crop 740 by 300 from
(380,380), convert to grayscale. The largest adjacent row jump in the
time and column mean fell from 4.761 to 0.346 of 255. This diagnostic
is specific to a fixed horizontal seam. A natural wave can also raise it.

A cascade used to fade as a unit at the footprint of its shortest wave.
08 and 09 add two filtered copies of the first slope transform using the
same phases and directional modes. If A, B and C are the nested fields
with cutoffs at 64, 20 and 8 cycles per tile, the reconstruction is
a A + (b-a) B + (c-b) C. Thus each disjoint frequency band is weighted
once. Its variance is weighted by the square of that amplitude, with
remaining energy left in the statistical BRDF. This adds two 256 square
complex scratch layers and two RGBA16F layers, 2 MiB total per field.
There are still two dispatches.

| Trial | Largest row step | Mean absolute interframe change | p95 change across hold |
|---|---:|---:|---:|
| 06 dry snapshot | 4.761 | 0.109 | 2 |
| 07 corrected snapshot | 0.346 | 0.063 | 2 |
| 08 filtered, 1.79 m/s | 0.340 | 0.112 | 2 |
| 09 filtered, 5.01 m/s | 1.133 | 0.993 | 13 |

Motion metrics include compression. The light breeze is still subtle.
The reflected ridge remains sharp at large distances where unresolved
slopes ought to spread the image over a wider angular range.

## Timing controls

L40S, 1920 by 1080, exclusive locks, P0 sampled every 100 ms. Off desktop.
Before the tilt and slope changes, the paired Sundial trial 05 measured
water.surface p99 of 0.1621 ms with clear lookup and 0.1684 ms with cloud
lookup. Both had the same graph. Warm means 102.32 and 102.20 fps over
690 intervals each, 0 above 33.33 ms. Two startup stalls per arm. No busy
samples below 90 percent clock in 74 and 73 samples respectively. One
run per arm cannot establish a difference this small beyond noise.

Trial 10, fbbadf8b. Tilt and return at 5.01 m/s. After discarding the
first 60 intervals, 1,040 frames averaged 117.60 fps. Wall p99 10.575 ms,
GPU p99 10.426 ms, maximum wall 20.061 ms. P0 median 2520 MHz, zero
of 94 busy samples below 90% clock. Four startup intervals over 33.33 ms,
maximum 239.77 ms. Water surface, waves and environment capture p99 were
0.412, 0.021 and 0.014 ms respectively. The two additional transforms
matched the CPU reference to 0.000419 maximum relative RMS error across
76, 2,000 and 50,000 m fetch. All 92 release tests passed across stw-app,
stw-clouds, stw-water-lakes and stw-water-rivers. Bench quick repeated
all three paths but reported clock_never_warm and clock_not_ok. No
reference desktop run. The combined scene still exceeds 10 ms p99.

The rapid repeat in 10 averaged 106.76 fps after 60 intervals, warm
wall p99 10.912 ms, GPU p99 10.653 ms. Zero of 540 warm intervals above
33.33 ms, two startup intervals above it. Treat these numbers as exploratory.
One of 57 busy P0 samples fell below 90% clock. Median P0 was 2415 MHz.
An interrupted sync lost the first rapid timing output, so the rapid
run was repeated separately. No performance improvement is claimed.
