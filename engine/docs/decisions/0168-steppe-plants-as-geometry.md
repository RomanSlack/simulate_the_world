# ADR 0168: The steppe's plants are drawn as geometry, and the far floor is their mean

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** materials, terrain (read only), trees-broadleaf (surface contract), apps/stw

## Context

ADR 0103 put sagebrush and bunchgrass on integer lattices and finds them by marching every view ray through them. The picture is right, the cost is not: a pixel tests up to several hundred cells, most of them more than once per frame across pixels, and a ray that runs out of steps falls back to a mean colour that shows as a flat sheet. A crown is also only a few ellipsoids with a noisy edge, which reads as a ball of moss closer than about 40 m.

## Decision

1. The placement of ADR 0103 stays as it is: the same lattices, hashes, density bytes and ground heights, now in `include/steppe_place.slang`, read by both ways of drawing.
2. The CPU lists tiles of 16 x 16 cells that touch the view. One compute pass tests each cell once and writes the plants that are in view into 20 buckets by size on screen; 20 indirect draws draw them.
3. A plant is a cloud of single triangles made from the vertex index: sprays on a few leafy heads and some stems for sagebrush, a sheaf of bent blades (two triangles each) for a tussock. The number of elements follows the plant's pixels (16 to 8,192, and 8 to 4,096), each element's size keeps the plant's leaf area, and the last fifth grow in. There is one form at every distance and no mesh switch.
4. From 0.30 m of footprint per pixel (sagebrush) and 0.06 m or 450 m (tussocks) plants are thinned by a hashed rank. The ones that stay grow by the inverse square root of their share, so projected cover is kept from any view direction.
5. Drawn plants fade out by rank between 0.45 and 0.80 m of footprint, or 1,450 and 1,950 m (sagebrush), and between 0.16 and 0.30 m, or 650 and 1,100 m (tussocks). The ground below takes over the same share as four parts for this sun and view: lit and shaded crown (a Lambert sphere at the phase angle), lit soil, and soil in shadow. The parts use the drawn plants' own light constants.
6. Plants write `trees_broadleaf.surface` and `vis.depth`, so cloud shadow, terrain shadow, fog and anti-aliasing treat them as they treat trees, and they stand in front of what is behind them.
7. Their colour is terrain's measured albedo at the plant (35 m nodes) times the ratios of ADR 0103, from one function (`sage_ratio`, `straw_ratio`) that the march, the drawn plants and the far mean share. Tussocks stand at 62 percent of ADR 0103's height: at full height they hid the sagebrush.
8. Set by eye or estimated, not measured: green of wet ground at 60 percent of ADR 0103, soil under the drawn plants at 0.88 (open) to 0.70 (salt pan) of it, light off sunlit neighbours at 0.045 of the full sun, and four fifths of the direct light going with a cloud. With `STW_STEPPE=1` the soil keeps its old brightness, so switching shows a step in the ground too.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Faster march (cost lanes work on it) | Lower cost, same form close up and same fallback where steps run out |
| Separate meshes for near, middle and far with camera-facing cards | Needs a switch between forms, and each switch has its own mean to match |
| Cards with an analytic crown profile past 100 m | Needs `discard`; triangles of the same count cost less and keep their outline |

## Consequences

- `STW_STEPPE=2` turns it on; it needs `--trees` (its surface). The march of ADR 0103 stays the default until the two failures under "Measured" are gone.
- The far mean is fitted (`bench/tools/steppe_mean.py`) to the plants' size and element count. Who changes `TUFT_LEAVES` or the crowns' form fits it again.
- 43 MB of video memory for instances.
- The order in which plants land in a bucket differs from run to run. It decides nothing visible, except when a bucket is full: then the plants left out differ.
- No wind yet, and no shadow into the trees' sun map; shadows on the ground come from the ground's own short march.

## Measured (2026-12-25, round 5; RTX 4090, shared with other lanes, indicative)

| View | Plants, p50 ms | `materials`, drawn | `materials`, march of the same code |
|---|---|---|---|
| vv009, 1920x1440 | 1.00 | 0.33 | 8.03 |
| vv001, 2816x2112 | 3.01 | 0.50 | 7.15 |
| owner, 1920x1080 | 0.36 | 0.26 | 0.99 |
| owner, low sun | 0.34 | 0.25 | 0.90 |

The drawn runs shared the card with more load than the march runs. Listing tiles takes 0.1 to 1.2 ms of CPU. The fullest bucket held 65 percent at vv001 (274,371 of 420,000).

Two failures by this ADR's own tests:

1. **A dark belt at low sun** behind the grass (owner pose, sun about 13 degrees high behind the eye). Lighting the soil seen along the sun and adding light between plants did not remove it; the cause is not found.
2. **Flicker on the vv009 walk is higher than the march's**: over detail, bands from the top 0.19 0.33 0.57 0.84 1.12 1.38 against 0.18 0.28 0.44 0.61 0.83 1.11 (third to eighth band; the march at 3cb94452). Fewer, larger elements on small plants lowered it from 0.19 0.38 0.70 1.00 1.26 1.48.

The mean colour is not the march's either: 0.73 to 1.21 of it by rows at vv009, 0.60 to 1.24 at vv001. Which of the two is nearer to terrain's measured albedo is not measured.

## How we would know we were wrong

- A step in brightness or colour at 0.45 to 0.80 m of footprint in any sun direction.
- Flicker on `bench/paths/vv009-walk.path.toml` above that of ADR 0103.
- More than 1.5 ms at vv009 on an RTX 4090.
