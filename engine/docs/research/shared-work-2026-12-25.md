# The same work done in several passes (2026-12-25, lane fast-twice)

Question: which quantity do two or more passes compute for the same pixel, plant or cell, do the results agree (a
difference breaks rule 4), and which layer should publish it. Line numbers are of swarm/fast-twice, 2026-12-25.
**Read** means counted in the source, **ran** means measured, **estimate** means neither.

"px" is once per ground pixel (sky pixels leave early), at both owner and olympus-air unless noted: the full-screen
passes run at every view, only the share of ground pixels differs.

| Quantity | Computed by | Per frame | Agree? | Should publish |
|---|---|---|---|---|
| Wind at a plant's root (`wind_pair`: 16 cell hashes and one 4-tap exposure lookup) | broadleaf.slang:180, leaves.slang:181, shoots.slang:84 (called at 312, 505), grass.slang:841 and 1138, near.slang:222, flowers.slang:159 | was once per vertex and per pass (camera, sun map); depends on the root only | same function; see shelter, next row | `wind` keeps the function; each plant pass evaluates it once per plant. Done here for broadleaf |
| Shelter of the ground on that wind (`wind_fraction`, ADR 0075) | grass.slang:552 (blades), shrubs.slang:315 (far shrubs) | per clump, px | **no (read)**: near shrubs and flowers left it out, so a shrub changed its lean where near hands over to far, and flowers wave in still grass. Down to 0.28 of the mean wind in a lee. Far grass wisps (841) and the canopy's gust sheen (2031) also leave it out | `wind` (one function with both factors). Near shrubs fixed here |
| Ground normal | `terrain.normal` read: rock.slang:665, app.slang `shading_normal`; rebuilt from 4 more depth reads and 4 matrix products: snow.slang:221, stand.slang:534, shrubs.slang:628, materials.slang:273 (then replaced by `terrain.normal` at 276; only its sign is used) | px, 4 passes | **no (read)**: facet normals against the smooth normal terrain shaded with. The albedo divided out of `app.surface_ldr` therefore differed between resolve, stand and shrubs | `terrain` (exists: `terrain.normal`, ADR 0028). one-light (ADR 0145) makes the division agree |
| Ground position from `vis.depth` | about 14 passes: stand.slang:109, shrubs.slang:103, snow.slang:148, materials.slang:151, rock.slang:277, the resolve, sun_vis, canopy, drift, sky, TAA, wetland, lakes | px, about 14 | yes, same matrix | nobody: one read and one matrix product cost less than a stored float3 (estimate) |
| Geodetic up and cube key | stand.slang:541-555 and shrubs.slang:548-559 (same two-step code, 3 atan2), rock.slang:314-323 (no atan2), snow.slang:231 (one step), resolve (geocentric) | px, 5 | **nearly**: up to 0.19 degrees between geocentric and geodetic up; keys agree to f32 (about 0.6 m) | `planet-shape`, as one shader function, not as a texture |
| Ecology state (`state_filtered`: 4 corners, about 7 buffer reads each) | stand.slang:235, shrubs.slang:144 | px, 2 | yes, copied code at the same level | `ecology`. **Not worth a texture**: about 0.03 ms net (estimate) after writing and reading 4 bytes per pixel |
| Other plant cover: lidar shrub grid (shrubs.slang `cover_at`), steppe cover (steppe.slang `cover_at`), grass and flower windows (CPU `community_at`) | 4 sources | px and at anchor moves | **not the same question**, and patches of steppe, grass and flowers do not line up with each other | `ecology`, only together with a visual reason |
| Rock share of a pixel (`rock_unmix`) | app.slang:594, stand.slang:581, shrubs.slang:646 | px, 3 | function yes, input **no**: each fed its own albedo (normals row) | `geology`; one-light aligns the input |
| Skylight factor on ground | app.slang:369, stand.slang:97, shrubs.slang:91 | px, 3 | copies, equal today | `lighting-gi`; one-light replaces them with one function |
| Cloud shadow on the sun | sun_vis.slang only, multiplied into `light.sun_vis` (ADR 0037) | px, 1 | yes | done right already |
| Haze and sun transmittance | sky.slang, reconstruct.slang (clouds), water passes | different pixels | yes, one shared function (`atmosphere_frame.slang`) | done right already |
| Tree shadow | sun map lookups in the resolve, leaves, lakes; far shadow in the resolve | different receivers | one map | done right already |
| Snow cover | snow.slang once, read by stand and resolve | px, 1 | yes | done right already |
| Ring of depth taps for contact | stand 8 to 16 at 30 m, shrubs 8 at 12 m | px, 2 | different radii on purpose | nobody |
| Ground height on the CPU (`height_at`) | grass, flowers, micro-plant, near shrubs, broadleaf, talus, blocks, duff, runoff, wind, snowfall | when an anchor moves, not per frame | **levels differ** (20 to 26), so two plants at one spot can stand on slightly different ground | `terrain`; no frame time to win |
| Patch noise (grass `patch8`, `sf_noise`, steppe `field_at`, flowers `fnoise`) | 4 fields | per clump, px | each has its own seed: not duplicates | nobody |

## What was shared, with numbers

**Broadleaf wind, once per tree and frame** (`trees_broadleaf.air`, switch `STW_TREE_AIR=0/1`). Counted by the engine
at 1920x1080 (indices; leaves run 4 vertices per 6 indices, wood at least 1 per 6):

| View | Trees | Camera wood / leaves (indices) | Sun map wood / leaves (indices) | Wind evaluations before | after |
|---|---|---|---|---|---|
| olympus-air | 4,562 | 1,765,998 / 938,046 | 76,176 / 1,901,442 | at least 2.2 million | 4,562 |
| owner | 2,498 | 972,468 / 1,306,962 | 0 / 0 | at least 1.0 million | 2,498 |

Pass times on an RTX 3090 with a shared lock (indicative, p50 ms, off then on): olympus-air `trees_broadleaf.draw`
0.19 to 0.12 and `.sun` 0.21 to 0.13; owner `.draw` 0.20 to 0.13; `trees_broadleaf.air` itself 0.006. Mean picture
difference on against off, in brackets off against off, of 255: olympus-air 0.015 (0.011), owner 0.050 (void: the third still ended in the engine's other light state, e_sky 30.23 instead of 28.95).
Pixels off by more than 8: 3 (8) at olympus-air, 124 at owner.

**Shelter for near shrubs** (`wind_fraction` in `shrubs.near`; changes the picture, no switch). In open ground the
stills are equal: 0.033 (0.052) inside the oak at 40.6700, -111.7900 and 0.053 (0.052) in the sagebrush. In a lee
(factor 0.28 of the wind): 24.4 (0.061) inside the oak at 40.6300, -111.7700 and 5.9 (0.031) at 40.6350, -111.7600.
There the oaks stand more upright and every leaf moves by some pixels, hence the large number. The two lean formulas
(near 0.004 h^2, far 0.012 h) still differ, so the hand-over is closer, not equal. The flowers still lack the factor.

