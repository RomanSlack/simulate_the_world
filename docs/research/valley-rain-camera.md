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
