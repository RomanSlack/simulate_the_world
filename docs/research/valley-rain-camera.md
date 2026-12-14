# Wasatch shower at walking height, 2026-12-13

## What the photos show

The [Salt Lake City Bonneville Shoreline](https://www.utah.com/destinations/cities-towns/salt-lake-city/hiking/bonneville-shoreline/) has a pale cloud lid, a brown path, straw above darker bases and islands of olive. The [Ogden section](https://www.utah.com/destinations/cities-towns/ogden/hiking/bonneville-shoreline-trail/) has a similar split between fine bright seed heads and large, dark groups. The paths contribute substantial contrast. Neither photograph matches the precise weather, exposure or pose. Exclude the sunny travel photos from the numeric comparison.

[Wasatch sagebrush](https://townlift.com/2022/10/wasatch-plants-big-sagebrush-artemisia-tridentata-nutt/) has woody forks carrying many narrow silver sprays. [Utah landscape views](https://www.audubon.org/news/to-remember-what-americans-can-achieve-working-together-look-utahs-sagebrush) show groups of crowns with grass visible through the gaps. Use this as a structure reference only. Species occupancy is approximate. [Riley Johnson's Timpanogos](https://fstoppers.com/media/951536) shows how different adjacent sightlines through a storm can be. Its dramatic lighting is a poor target for exposure matching.

## Camera experiment

Record live apps/stw at 1920x1080, rain preset, 51 degree vertical field of view, eye 1.7 m. At 0.15 s look 0 19, stop at 1.0 s, Ctrl at 1.1 s, W at 1.2 s. Sample at 1.70 s. Resize to width 640 preserving aspect. In the bottom 128 rows, C is mean pixel max minus min RGB, and spread is the population standard deviation of 80 block means (32 square pixels, encoded Y' weights .213/.715/.072). Ridge span is P90 minus P10 of Y' at x [280,430), y [125,166). Units are 8-bit code values. Local evaluation images are rain-study/imgs1 and imgs0 under the valley-view reference folder.

| Clip or reference | C | Spread | Ridge span |
|---|---:|---:|---:|
| Salt Lake | 49.1 | 22.4 | n/a |
| Ogden | 46.9 | 27.6 | n/a |
| 54 original | 60.4 | 8.5 | 23.9 |
| 55 neutral | 39.3 | 7.8 | 23.4 |
| 56 variable shower | 60.4 | 8.5 | 27.1 |
| 57 field, dark | 47.2 | 8.6 | 18.0 |
| 58 field, brighter | 50.6 | 9.0 | 27.9 |
| 59 growth | 50.5 | 9.8 | 28.2 |
| 60 head and base | 49.3 | 10.7 | 28.5 |
| 61 sparse shoots | 48.7 | 12.1 | 28.0 |
| 62 broad shoots | 42.9 | 13.4 | 28.5 |
| 64 cutout sprays | 43.5 | 12.6 | 29.3 |
| 65 lower forks | 43.6 | 14.0 | 28.5 |
| 68 irregular sprays | 44.5 | 13.6 | 28.5 |

The brighter camera by itself moved mean foreground RGB from (115,94,55) to (130,113,79), close to the Salt Lake image (132,112,83). It barely changed patch contrast. Adding grouped growth and low woody sprays made a larger difference there. The photo still has substantially more variation and a brighter sky. Run 68 trades a little block contrast for less periodic silhouettes.

## Timing

L40S, 1080p, unpaced rain-walk.txt, vertical FOV 68, no recorder or pose log. Exclusive lock. Final 70 clock samples in each trial were P0 at 2505 or 2520 MHz. The last column is a diagnostic sorted GPU sample at floor(0.99 N) from graph frame 32 onward. The original p99 column includes startup.

| Run | Mean FPS | Frame p99 ms | GPU p99 ms | GPU after warmup ms |
|---|---:|---:|---:|---:|
| 53 baseline | 81.27 | 15.074 | 9.010 | 8.830 |
| 63 full crowns | 79.83 | 15.002 | 9.989 | 9.070 |
| 67 reduced stems | 82.83 | 15.999 | 21.715 | 9.028 |
| 69 irregular | 82.92 | 15.002 | 22.723 | 9.012 |

In run 69 all GPU samples over 10 ms were frames 0 through 11. The startup regression needs investigation. The 10 ms frame gate is open. No desktop Dive measurement.

## West-facing shadow diagnostics

The repeatable wind crop uses 40.678 N, 111.782 W, heading 252, pitch -4, FOV 51, 17:45 UTC and AOD .035 on the same day. Keep the camera still until 1.8 s. Decode 36 frames from 0.45 s, crop x 320 y 680 w 1280 h 360 and resize to 640 by 180. Count Y' under 12 as a proxy for crushed shadows. This includes genuine occlusion. Mean absolute frame differences include wind and compression, so distinguish them from flicker.

The initial AA comparison was confounded. Disabling AA held the cloud reset flag high every frame. Debug views 88 and 89 showed the same hillside in shadow and then direct light. In 80 and 81 green sky irradiance was 7.179 versus 11.883. After moving the reset out of the optional AA block, 90 and 91 both gave 7.364. This pair includes an experimental diffuse return from rain which barely changed the shaded hillside and was dropped. Keep temporal AA. Focus off did not fix the dark plants.

| Run | Variation | Under 12 (%) | Mean absolute Y' change | Mean absolute RGB minus Y' change |
|---|---|---:|---:|---:|
| 80 | Original | 9.806 | 2.446 | .491 |
| 81 | AA off, cloud reset bug | .548 | 10.776 | .532 |
| 82 | No focus | 9.824 | 2.450 | .483 |
| 83 | Ground mask, grazing blend | 5.382 | 2.515 | .500 |
| 84 | Current frame, jittered | 6.576 | 9.136 | .633 |
| 85 | AA off, cloud reset bug | .472 | 10.969 | .524 |
| 86 | No jitter | 5.593 | 2.427 | .502 |
| 87 | Identity temporal pass | 8.890 | 10.748 | .611 |
| 90 | Fixed reset, rain return | 4.851 | 2.542 | .505 |
| 91 | Same, AA off | 8.595 | 6.113 | .490 |
| 92 | Gentler camera, no rain return | .987 | 2.563 | .468 |
| 94 | Two-sided foliage sky | .742 | 2.561 | .468 |
| 97 | Ground isolation and pigment | .457 | 2.549 | .495 |

At 2.80 seconds a 172 by 180 crop starting at (1300,680) contains the dark broad leaves. The fraction below 12 went from 18.682% in 80 to 4.964% in 94 and 0.497% in 97. Crops include nearby grass and are not segmented leaf masks. In the static wind crop, mean 20 by 20 block RGB divided by the sum of the three channels changed by .001771 per frame in 80 and .001054 in 97 (mean absolute change across channels and blocks). Normalisation makes dark, compressed blocks noisy. Absolute luma variation rose and raw chroma change was almost unchanged. Do not claim flicker is solved.

West overlook starts at 40.696 N 111.7825 W, 1710 m ellipsoidal eye height. Replay rain-west.txt at 51 degrees, 1080p. L40S exclusive unpaced results, final 70 clock samples P0 2520 MHz. Run 79 to 99 mean FPS fell 60.14 to 58.74, frame p99 20.001 to 20.003 ms and GPU p99 12.895 to 13.076 ms. Grass p99 1.143 to 1.195 ms. The 10 ms gate remains open. Clips 97 and 98 recorded at 30 FPS with zero dropped captures.

## Overlap between explicit plants and the thicket pass

A single leaf crop missed a second failure. In the default west start frame, removing either grass or shrubs removed the near-black outlines. In combination, the thicket pass replaced partially covered blades and the ground behind them with a projected canopy and gap estimate. Fully covered blades had a separate path. That discontinuity was visible at the edges of moving plants.

Replay at 1920 by 1080, 51 degree vertical FOV. Press left at 0.1 s, W from 1.8 to 3.4 s and quit at 4 s. Decode 36 frames from 0.40 s before walking. Crop the left slope at (0,648), size 768 by 432, then resize to 384 by 216 before taking the measures above.

| Run | Treatment | Under 12 (%) | Under 24 (%) | Mean absolute Y' change |
|---|---|---:|---:|---:|
| 100 | Both layers | 1.696 | 7.249 | 1.371 |
| 101 | No projected shrubs | .428 | 4.366 | 1.024 |
| 102 | No grass geometry | .496 | 4.282 | 1.043 |
| 104 | Distance fade only, wetness still blocked | .006 | .235 | .763 |
| 107 | Blade mask only | .415 | 2.889 | 1.265 |
| 108 | Local ground coverage plus blade mask | .434 | 4.360 | 1.027 |

Run 104 lost wet ground shading where invisible shrub cover still blocked rain. Run 107 retained flat green patches. Run 108 uses one cover value for shading, litter, wetness and runoff. At the second shoulder the original wind crop from 97 to 109 fell from .457% to 0% below 12 and mean absolute Y' change from 2.549 to 1.083. Mean absolute RGB minus Y' change increased from .495 to .549. This is a coverage fix. There is still a vegetation density difference where grass replaces the projected understory.
