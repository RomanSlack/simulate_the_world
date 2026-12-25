# The orbit entries of BLOCKS-MAIN (block-orbit, 2026-12-25)

Entries: orbit 361f5c5b and 60f48f27. Question: what do the albedo atlas and the sea glint cost, is
there a cheaper form of the same picture, and which data must be installed. Nothing here was
rendered or timed on a GPU. MB is 10^6 bytes.

## 1. Atlas memory

One `Rgba8UnormSrgb` texture, one mip level, one layer, tiles of 68 x 68 texels in a square of
`ceil(sqrt(pages))` tiles (`terrain/src/gpu.rs`, `albedo.rs`). Page counts read from the files:

| set | pages | atlas | memory |
|---|---|---|---|
| v1, v5-june, v5-july (installed now) | 3,583 | 4,080 x 4,080 | 66.6 MB |
| v6-fall / v6-june, v6-july | 12,189 / 12,192 | 7,548 x 7,548 | 227.9 MB |

The step is +161.3 MB (153.8 MiB). BLOCKS-MAIN's +157 is right to 3 %. Pages of v6-fall by level 6
to 18: 6, 24, 96, 384, 1536, 2997, 215, 799, 1232, 1397, 2363, 240, 900.

## 2. What is sampled at each distance

A pixel reads two tiles: cells of 0.5 to 1 pixel and the level above, or the deepest level that
exists there. Tiles that can be read when the camera looks in every direction at once
(`terrain/tools/albedo_tiles_used.py`, 1080p, 45 degrees; an upper bound, one frame sees less):

| height over Utah | tiles | levels that hold most |
|---|---|---|
| 7,548 km | 1,283 | 10, 11 |
| 1,438 km | 2,549 | 13, 14 |
| 148 km | 5,405 | 15, 16 |
| 31 km | 5,495 | 15, 16, 18 |
| 88 m | 3,690 | 16, 18 |

At most 5,582 of 12,189 tiles at 600 poses over Utah and its neighbours; the median of 300 random
places on the globe is 172 at 400 km. So more than half of the atlas is idle at any moment, but a
cache of 4,096 tiles (fast-celestial's design, 77 MB) is smaller than the bound over Utah, and it
needs counted references from clusters to tiles. Not taken.

## 3. BC7 instead

`STW_ALBEDO_BC7=1`: the same atlas in BC7 blocks. No shader change, no streaming, 17 blocks per tile
side, so no block mixes two tiles.

| set | now | BC7 |
|---|---|---|
| v5 | 66.6 MB | 16.6 MB |
| v6 | 227.9 MB | 57.0 MB |

Error on all 56 million texels of v6-fall, in steps of 255, against today's bytes:

| level | mean on land | 99 % | 99.9 % | mean brightness shift |
|---|---|---|---|---|
| 9 | 1.08 | 8 | 17 | -0.11 % |
| 10 | 1.06 | 8 | 19 | -0.07 % |
| 11 | 1.06 | 9 | 25 | -0.07 % |
| 13 | 0.56 | 3 | 4 | -0.01 % |
| 16 | 0.43 | 2 | 4 | -0.01 % |
| 18 | 0.31 | 2 | 3 | -0.08 % |

It is not lossless. The large errors sit on single odd texels and on coasts of the coarse levels:
10 % of coast texels are off by 9 or more, the worst texel by 175. Levels 12 to 18, which the valley
and the last 1,400 km over Utah use, stay within 3 steps for 99 %. Picture of the worst kind of area
(level 11, data only, not an engine render; now, BC7, and the worst page enlarged with 8 times the
difference): `gallery/2026-12-25/block-orbit-01-atlas-bc7-data.jpg`.

Encoding takes 5.9 CPU seconds for v6 and 1.4 for v5 (one core, pod 3), spread over the thread pool
at start and at each season change. If that hurts, the blocks belong in the page files.

The upload runs without a validation error on an L40S with the v5 page set (test
`the_device_takes_the_bc7_atlas`).

**Off by default**, because no render has shown the pictures to be equal. Wanted: one pair from one
binary at 1,000 km over a coast and one at 7,500 km.

## 4. Sea glint

- Speed: left alone. fast-celestial and cost-water both counted 24 lattice hashes per sea pixel, no
  cost over land. A brightness threshold saves under 0.02 ms (fast-celestial's estimate), and a
  footprint filter saves nothing: the finest octave is 80 km, resolved at 12 km per pixel.
- Hand-over: there is none. The sea has one form at all distances; the near water is the lakes and
  rivers, and no lake of the region raster lies below sea level (agree-water's table says the same).
- Width against the near water's formula (`ocean/src/brdf.rs`) at the same wind, without gusts
  (`terrain/tools/sea_glint_agree.py`), wind 8 m/s. Width is the solid angle above half the peak:

| sun from the vertical | width: orbit form in the branch | with wave shadowing | near water | share of beam returned, same order |
|---|---|---|---|---|
| 20 | 0.422 sr | 0.422 | 0.421 | 0.021, 0.021, 0.022 |
| 45 | 0.264 | 0.314 | 0.322 | 0.026, 0.026, 0.031 |
| 60 | 0.039 | 0.021 | 0.024 | 0.055, 0.054, 0.060 |
| 80 | 0.0113 | 0.0037 | 0.0038 | 0.23, 0.21, 0.20 |
| 88 | 0.0057 | 0.0018 | 0.0018 | 0.82, 0.37, 0.34 |

  The branch's form agrees with a high sun and is up to three times too wide and too bright with a
  low one. The column "with wave shadowing" is Smith's term and a floor of 0.001 instead of 0.1 on
  the view cosine. orbit has the same repair in c4ffdeb1d (floor 0.02), not merged yet: take that.
  Left over: at 45 degrees Schlick's Fresnel is 17 % too dark.

## 5. The v6 data

The code looks in `$STW_DATA/derived/terrain`. Every file named by `index.json` must be there with
the right size, otherwise the older set is taken with one WARNING line per set (since 8e519d765).

| folder | files | own size | falls back to |
|---|---|---|---|
| `v6` | index.json, L06 to L16.pages; L17 to L23.pages are links into `v4` | 219 MB | v4, then v2 |
| `albedo/v6-fall` | index.json, A06 to A18.pages | 451 MB | v1 |
| `albedo/v6-july` | same | 451 MB | v5-july |
| `albedo/v6-june` | same | 451 MB | v5-june |

`v6` also holds `checkpoints.bin`, a link into `v4`; the checksums are in `terrain/tools/v6.sha256`.

Seen with `ls`, 00:32 to 00:56: **installed nowhere**, neither on the desktop nor on pods 1 to 8. Copies:
pod 3 `/dev/shm/orbit` (lost when the pod stops) and the desktop
`/home/roman/stw-swarm-keep/orbit` (all four sets). In the desktop copy the links of level 17 to 23
point to `/dev/shm`, which is not there; `install_v6.sh` makes its own links, so that is harmless.

Owner decides:
1. Install v6 on the desktop and wherever pictures are made, all at once
   (`terrain/tools/install_v6.sh SRC TERRAIN`, 1.6 GB per machine). Until then every picture shows the
   old ground. Afterwards older "before" pictures no longer count.
2. v6 alone, or v6 with terrain-a's rebuilt cliffs (`v6-rock1`, ADR 0092, Proposed).
3. BC7 atlas as the default once a pair of renders looks equal. Without it v6 costs 161 MB more.
