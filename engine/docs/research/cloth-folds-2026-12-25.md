# Why Olympus's rock looks like cloth: which terrain level makes the folds

2026-12-25, lane cloth-folds. Pictures: `gallery/2026-12-25/cloth-folds-01-levels.jpg`, `cloth-folds-02-hooks-are-mesh.jpg`.

**Answer: no level of ours makes them. The 1 m lidar itself holds the pleats, so switching levels off cannot cure them. New
form has to replace them.** Page set r4 does that for folds of 16 m and longer. At 8 m and
below it swaps pleats for relief two to five times the lidar's, which our mesh cannot draw: most black hooks come from there.

## Measured

Bare rock (geology share over 0.85, slope over 38 degrees), two boxes on Olympus: A, 29,300 m2 at pose `west`, 80 to 1,000 m from
the camera; B, 45,900 m2, 840 to 1,940 m east of it. Reference: the raw USGS 1 m tile of 2023. Octave bands.

| Box A, wavelength | 1 m | 2 m | 4 m | 8 m | 16 m | 32 m |
|---|---|---|---|---|---|---|
| Relief, RMS cm: raw lidar | 1.8 | 7.3 | 18.4 | 40.4 | 77.8 | 139 |
| default pages, level 23 | 1.7 | 6.9 | 17.7 | 39.9 | 77.2 | 138 |
| without 23 / without 23 and 22 | 1.1 / 0.6 | 4.8 / 2.6 | 13.6 / 8.4 | 35 / 26 | 75 / 66 | 137 / 133 |
| g1 | 8.7 | 24.9 | 40.0 | 73.1 | 126 | 201 |
| r4 | 9.6 | 27.3 | 41.6 | 71.7 | 118 | 185 |
| **Streak ratio**: raw lidar | 1.50 | 1.50 | 1.51 | 1.53 | 1.64 | 1.71 |
| default pages | 1.28 | 1.40 | 1.50 | 1.53 | 1.64 | 1.69 |
| g1 | 1.30 | 1.32 | 1.36 | 1.39 | 1.46 | 1.56 |
| r4 | 1.34 | 1.37 | 1.39 | 1.38 | **1.29** | **1.25** |
| **Bend of the normal**, degrees: raw lidar | 18 | 18 | 26 | 33 | 36 | 35 |
| default pages / r4 | 18 / 52 | 17 / 47 | 26 / 51 | 33 / 52 | 36 / 47 | 34 / 41 |

Streak ratio: slope of the band across the hill over slope down it, per metre of rock face. Its floor here is about 1.25, not 1: noise made
round on the face reads 1.17 to 1.27, noise round in plan 1.29 to 1.41. rock-mapping's 2.48 (sunlit mesh) and 1.71 (unlit) are image
measures; compare rows here only with each other.

Box B, streak at 4 / 8 / 16 / 32 m: raw lidar 1.59 / 1.67 / 1.83 / 2.06, default 1.61 / 1.67 / 1.83 / 2.05, g1 1.58 / 1.70 / 1.80 / 1.83, r4 **1.34 / 1.26 / 1.32 / 1.58**.

1. **The lidar holds the pleats.** Default pages have 0.94 to 0.99 of its relief from 2 to 32 m and the same streaks from 4 m up. After the known datum
   shift (1.5 m east, 0.5 m north) they differ by 11 cm RMS in A, 18 in B. The CPU pictures of both show the same pleats (sheet, 1 and 2).
2. **Not wide triangles between ground points.** Only 0.1 % of the survey's cells there bend less than 1 cm, 4 % less than 5 cm; the median is 29 cm.
3. **Levels off, in the engine** (`west`, no rock, no plants, without 23, 22, 21, 20 in turn): the pleats get wider and rounder, never flatter (sheet, 4 and 5).
4. **The cloth wavelength.** The streaks are strongest at 16 to 32 m. A test for "too few sharp edges" did not single out any wavelength: the bends of
   the lidar are not evenly round (99th over 50th percentile 3.1 to 5.0; round noise 1.6 to 4.1), and r4 is no clear step up (3.1 to 5.7).

**Reading, making or noise?** None of them. The bicubic reading and resampling cost 6 % at 2 m and 4 % at 4 m on this rock. The added noise is
rounder than the rock (edge number 5.05 to 4.49 at 1 m) but small: 0.9 cm RMS at 1 m, 1.9 at 2 m. By the split rule it is drawn only nearer than about 450 m at `west`.
The missing 1 to 3 cm grain (band-10-1mm) is material near the eye, far below these waves.

## What r4 leaves

- **1 to 8 m: too rough.** Relief 3.7, 2.3 and 1.8 times the lidar's at 2, 4 and 8 m in A (2.8, 1.8, 1.5 in B). Streaks at 1 to 4 m fall only from 1.50 to 1.37 in A.
  A 1 m survey cannot show waves under 2 m, so there the excess is not proved.
- **Its `--flatten` step does not remove pleats.** It works where the survey counts as quiet: about 30 % of A, 50 % of B. Alone it lowers the 8 m
  relief by 4 % (A) and 9 % (B) and the streaks do not fall. With `--calm` opened to all rock still only 27 %, streaks unchanged. The gain above comes from blocks and sheets.
- **Black hooks and black teeth: same fault, very probably.** A mesh of 1 m cells misses r4's surface by 39 cm RMS (99th percentile 1.6 m), the default pages by 8 cm.
  At pose `face` with r4, dark pixels fall from 3.7 to 2.6 % when mesh cells go from 4 to 2 px, and the rows of teeth on ledges go (second sheet). The large clefts
  stay dark: they are form. rock-mapping's own page variant was not rendered.
- At `west` r4 raises dark pixels on the slab from 1.4 to 4.4 %, and by my eye it is not better there than the default. Its three blind wins are against g1, none at
  `west`. rock-mapping did get a clear blind win at `west` for its own variant of these pages over the survey pages, both under terrain-b's joint network
  (`STW_QZ_WEATHERED=3`), and a narrow loss at `face`, because of the hooks. My stills are without that network.

## What to try first

1. **Switch r4 on** (`layers/terrain/tools/install_v6.sh`, then `STW_TERRAIN_PAGES` and `STW_GEOLOGY_ROCK`; ADR 0092 needs the owner). Before that, one blind pair r4
   against the default pages at `west` and `face`, both with the joint network: if r4 loses, do step 2 first.
2. **Second, one parameter in `layers/terrain/tools/wasatch_rock.py`: `--chips '[]'`** (default: chips of 4.5 and 2 m). A mesh of 1 to 2 m cells cannot
   carry chips of 2 m; leave that size to the joint network in the rock material. Expected: the 1 to 4 m relief and the hooks fall. Guessed, no pages built.
3. Do not raise `--flatten` or `--calm` against pleats (measured above). A blur along the strike (6 m, 80 %) takes the streaks to the floor up to 16 m (1.59 to 0.84 at 8 m), but
   **alone it looks more like cloth, not less** (sheet, 6). So a low streak number is not a good picture. Useful at most as the base under r4's blocks.
4. A 2 px mesh cures most teeth, at 3.9 times the clusters (terrain-a's count). Only for steep rock, and only after timing.

## Proved, guessed, not done

- **Proved here (two boxes, one mountain):** points 1 to 3, the r4 numbers, that `--flatten` leaves the streaks, that a finer mesh removes many black spots at `face`.
- **Guessed:** that the pleats are real rock. cause-teeth found 2013 and 2023 lidar agreeing on the next tile (r .964 at 4 to 8 m), I had one survey here. The photo looks
  flatter partly because of softer light; how flat the slab is cannot be read from it. Also guessed: the effect of `--chips '[]'`.
- **Not done:** level by level at vv014. There only default pages and r4 were rendered. g1 has numbers but no still. No timing, no blind review.
- **Stills:** 12, pod 8 (RTX PRO 4500), program of night-report at 217f56070, built 00:55. That is F8, older than the tip, with the same height, page and selection code
  as 5d9e9faa3. `--no-albedo --no-rock` still tints rock and soil differently, so "grey" is nearly, not fully, flat. The raw lidar cannot be loaded into the engine, so its
  picture is a CPU one.

Tools: `layers/terrain/tools/cloth_folds.py` and `cloth_folds_cure.py`; both need `band_handover.py` and `landform_stats.py` from swarm/band-3-1.
