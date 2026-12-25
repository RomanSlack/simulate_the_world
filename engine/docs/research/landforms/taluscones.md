# Talus cones and aprons: relief from 32 m to 2 m

2026-12-25, form-taluscones. Code: `layers/terrain/src/landforms/taluscones.rs` (`raw`, `weight`, `relief`).
Marked: **M** measured here on 1 m lidar, **R** read in a source, **D** derived, **E** estimate.

## What the lidar shows

Thirteen windows of 128 m on 11 cones and aprons, 1 m USGS lidar, high and front Wasatch. A smooth surface
through the 32 m block means is taken off first, else the tilt of the ground counts as relief.

| 128 m windows | fit (6) | test (7) |
|---|---|---|
| RMS relief of 1, 2, 4, 8, 16 m blocks in the next larger block, m (M) | 0.091, 0.154, 0.238, 0.365, 0.527 | 0.076, 0.128, 0.206, 0.326, 0.495 |
| Spread between windows (standard deviation of the logarithm) | 0.11, 0.09, 0.05, 0.06, 0.18 | 0.21, 0.23, 0.27, 0.31, 0.35 |
| Roughness across the fall over along it, at 2 and 8 m (M) | 1.39, 1.52 | 1.28, 1.43 |
| Bending over 2 m across the fall: median, 98 % (M) | 0.149, 0.696 | 0.122, 0.550 |

1. **The relief sits in few places.** In plain noise the 98 % value of bending is 3.45 times the median. Here it
   is 4.5 to 4.7 at 2 m. Most of a cone is quiet; furrows and hollows carry the rest. This decides the picture:
   noise with the right octaves looked wrong everywhere (see Tried).
2. **Furrows (M, 3 sections at 442395 4492351, 438231 4493065, 438277 4493065):** 8 to 13 m from levee to levee,
   0.5 to 2.0 m from levee to floor, levees 0.2 to 0.7 m above the ground outside, one side often missing,
   80 to 150 m long, slightly bent, one to three in 128 m or none.
3. **Hollows between two cones** are V-shaped creases (436706 4497470); one gully is 3 m deep and 23 m wide.
4. **Profile (M, 9 fall lines per cone):** 34 to 37 degrees at the top, within 4 degrees of that over the upper
   half, then easing to 15 to 21 in the last tenth. Scout-talusfans found the same at Lake Blanche: 35 to halfway, 17 at the end.
5. **The foot is 1.3 times rougher** than the upper cone in 1 and 2 m blocks (0.107 against 0.081 m), the same
   at 8 m (M, 236 cells of 32 m). On single cones the sign varies, as it does for sorting.
6. Not found at 1 m: a finely channelled top beyond the furrows. Narrow streaks made the picture worse, so there are none.

Process: rockfall sorts by size, because large stones roll farther, and debris flows cut the upper cone and
drop levees and a lobe below. The cone body itself (100 to 300 m) is in the level-18 surface and is not made again.

## Generator

- **Furrows and hollows**, cells of 64 m: 3 of 10 hold a furrow, 2 of 10 a hollow (E, set on the fit windows). Cut
  deep at the top, levees growing downslope, a lobe at the end. The direction is the coarse gradient at the
  place itself, so on a cone they run straight from the apex and meet in the hollow between two.
- **Swells** 10 to 19 m wide down the fall, and **uneven ground** in six octaves with cells of 32 to 1 m.
- **Stone size:** ln d50 is linear in rise over run, 35 degrees (top) to 14 (foot). D from the profile above and
  the zones of Gray 1971, table 6.3 (R, by scout-talusfans); constants fitted by bind-sorting. Granite 0.105 to 0.72 m, limestone and shale 0.065 to
  0.23 m. All else 0.13 to 0.48 m: quartzite fan at Lake Blanche, from lidar roughness (R, scout-talusfans).
- **Loose:** 1 m at the top, 12 m at mid fall, 1 m at the toe (E). Geophysics gives 15 to 30 m as common largest
  thickness (seen only in a search extract of a review of talus slopes, not opened), so this is on the low side.
- **Weight:** slope 12 to 21 degrees fading in, 39 to 43 fading out; a cliff above; not in gullies (curvature
  across over 0.006 to 0.012 per m), not on bare rock. Checked on eight places of form-place's `fields.md`.
- **Cost:** 42 hashes (9 furrows, 9 swells, 24 noise), 2 square roots, at most 3 sines; 2.0 us a call on pod 5
  under load. Stateless, 3 x 3 cells at most.

## Result on the test windows

The generator on the coarse surface of the seven test windows, four addresses each. Margins (1.3 times for an
octave, 1 degree for the median slope, 2 for quantiles 0.1 to 0.9) were set before the first look. I had seen the
lidar numbers of the test windows by then. After the first look the generator was changed on the fit windows only,
but the test was run after each change, so it is not blind.

| | generator against lidar |
|---|---|
| Slope quantiles 0.1, 0.25, 0.5, 0.75, 0.9, 0.99 | -1.1, -0.5, 0.0, +0.4, +0.7, -0.2 degrees |
| Blocks of 1, 2, 4, 8 m | 1.14, 1.05, 0.99, 0.93 times |
| **Blocks of 16 m** | **0.50 times: a miss** |
| Across over along at 2 and 8 m | 1.27, 1.05 times |
| Bending, median across at 2, 4, 8 m | 1.09, 1.21, 1.31 times |

**The miss at 16 m.** The lidar holds outcrops and long swales there. More noise closes the gap (0.75) and
makes round blotches 30 m apart, because the zero mean per cell folds long waves into bumps. The place for it is
the coarse surface: a real 30 m page plus a sharper hollow line, not this file.

**What the pictures show** (test windows, `form-taluscones-01.jpg`): furrows read as furrows, but on the quiet test cones
ours are deeper and more frequent than the real ones (bending, 98 % value, 1.3 to 1.5 times lidar), and where the fall
line turns a furrow bends with it more than a real one does. The cobbled look at 2 to 4 m is crisper in the lidar: blocks.

**Contract runner of bind-seams** (240 places, real cell metrics, six faces): height, weight, debris, edges, means and
bits pass. It reports four stone-size jumps. They come from its own cut (`contract.rs:128`, stone size 0 below weight 0.05).

**Each test was seen to fail:** noise doubled, toe stones 0.9 m, mean shifted by 0.1 m, a 0.05 m ramp per cell, no gully
term. Exception: the test on same bits was not seen to fail on a wrong hash stream.

## Tried

- Five octaves of noise fitted to the lidar's octaves: numbers right within 1.2 times, picture wrong (relief everywhere).
- Furrows and hollows with the noise halved: looks like the lidar. Kept.
- Noise with a 32 m cell at full strength across the fall: 16 m blocks 0.75, blotches. Cut to a third.
- Swells at 1.0 m height: combed, ratio across over along 1.7 to 1.9 times lidar. Now 0.45.
- Streaks 2 to 5 m wide on the upper cone: hair. Removed.
- Direction of noise from the gradient on level ground: a step where the gradient turns. Now fades out below 24 degrees.

## Open

- Not every cone is sorted (Cecret, scout-talusfans). A hash per cone for the strength of sorting is not in.
- `ground` says Colluvium on talus, so the rock of the wall above is unknown and all talus gets the quartzite sizes.
- The furrows do not know the chute above. With `area` along the fall line they could start under it.
- Waves under 2 m are left to the band lanes: height pages hold nothing shorter than 2.2 m.

Sources: Gray 1971 ([scan](https://www.collectionscanada.ca/obj/thesescanada/vol2/QMM/TC-QMM-67745.pdf)) and Lake
Blanche numbers through `docs/research/talus-fans.md` of swarm/scout-talusfans; lidar USGS 3DEP 1 m, Utah 2020.
