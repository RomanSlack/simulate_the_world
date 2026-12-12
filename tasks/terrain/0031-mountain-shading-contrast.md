---
id: terrain-0031
layer: terrain
title: Mountain shading contrast at 8 to 25 km from the Valley View
status: claimed
owner: claude-agent-terrain5
branch: terrain/0031-mountain-contrast
claimed_at: 2026-12-12
depends: []
metric: valley-view/mountain fine-band contrast (layers/terrain/tools/mountain_terms.py, 1-2 px band, twin and lone boxes vs vv001/vv009)
---

## Goal

The owner's priority, via the lead (2026-12-12). In vv001, vv003 and vv009 the Wasatch faces show deep dark gullies and bright ribs. Ours read as soft, low-contrast green humps.

Find which term is missing at 8 to 25 km:
- cast shadows from ridges at that sun;
- sky occlusion of gullies;
- normal detail;
- haze flattening.

Measure each one's contribution on the owner view, then fix the biggest. Score with forest1's matched-pose renders of vv001, vv003 and vv009 when they land.

## Measurements, 2026-12-12

Setup:
- L40S, live engine.
- Owner view: `--stand 40.701214,-111.858794,156,2 --fov 40 --size 1920x1080 --utc 2012-06-25T21:00 --exif 8,0.0025,100`, i.e. fixed exposure so variants compare.
- Tool: `layers/terrain/tools/mountain_terms.py`. It computes band-pass contrast of linear luminance on two face boxes: twin (Olympus to Twin Peaks, about 10 to 15 km) and lone (about 20 km). Photos are resampled to the same 27 px/deg, where 1 px is about 10 m at 15 km.

| Run | twin 1-2 / 2-4 / 4-8 / 8-16 px | lone 1-2 / 2-4 / 4-8 / 8-16 px |
|---|---|---|
| base | 0.045 / 0.046 / 0.057 / 0.068 | 0.029 / 0.029 / 0.034 / 0.038 |
| `--no-sun-vis` (no cast shadows) | 0.045 / 0.046 / 0.057 / 0.068 | 0.029 / 0.029 / 0.034 / 0.038 |
| `--no-sky-vis` (no sky occlusion) | 0.045 / 0.046 / 0.057 / 0.068 | 0.029 / 0.029 / 0.034 / 0.038 |
| normal tiles off | 0.042 / 0.045 / 0.057 / 0.068 | 0.028 / 0.029 / 0.033 / 0.037 |
| normal tiles 128^2 to 240^2 (measurement hack) | 0.044 / 0.047 / 0.060 / 0.071 | 0.030 / 0.030 / 0.033 / 0.037 |
| `STW_TERRAIN_FINE_PX=0.5` | 0.047 / 0.047 / 0.057 / 0.068 | 0.030 / 0.030 / 0.035 / 0.038 |
| AOD 0.01 (default 0.05) | 0.063 / 0.064 / 0.079 / 0.092 | 0.040 / 0.041 / 0.048 / 0.052 |
| `--no-forest` | 0.037 / 0.041 / 0.054 / 0.065 | 0.028 / 0.029 / 0.034 / 0.037 |
| shading only (`--no-albedo --no-forest`) | 0.022 / 0.023 / 0.026 / 0.028 | 0.013 / 0.014 / 0.019 / 0.019 |
| photo vv001 (Twin Peaks, about 20 km) | 0.064 / 0.050 / 0.047 / 0.052 | |
| photo vv009 (Lone Peak, about 12 km) | 0.050 / 0.046 / 0.049 / 0.049 | |
| photo vv003 (Lone Peak, about 16 km, June snow) | 0.033 / 0.033 / 0.037 / 0.040 | |

**Contribution of each listed term at the owner view's sun** (2012-06-25 21:00Z, sun about 62 deg up in the WSW):
- **Cast shadows: 0.** `--sun-vis-debug combined` shows the faces fully lit; 0.2% of mountain-band pixels change. At this sun no ridge shades the west faces. The photos are from similar afternoons (vv009 20:36Z, vv003 19:38Z), so this term is not what they show either. vv001 at 23:21Z has a lower sun.
- **Sky occlusion: 0.** The sky-visibility map is 0.85 to 1 on the faces. At this sun the sky is a small share of the light, so 0.2% of pixels change.
- **Normal detail: 4 to 7%** in the finest band (twin). 74,206 clusters are drawn against 16,384 normal tiles, but nearly doubling the tiles (a measurement-only hack) moved the bands only -2 to +6%. The tiles are not the bottleneck.
- **Haze:** the largest lever. AOD 0.05 to 0.01 raises every band by 38 to 40%, and 0.10 lowers them by about 30%. But the photos are as hazy as ours or hazier. The darkest mountain pixels relative to the sky just above the ridge (p10/sky) are 0.43 to 0.67 in the photos against 0.43 in ours, and the photo days are not cleaner than AOD 0.05. Lowering AOD would fit the number without matching the air, so haze is not the missing term.

**What is missing.** The photos carry their contrast in the finest bands: 1-2 px is the largest band in vv001, and the bands are flat in vv009. Ours rises toward coarse scales, so we have large patches and too little at 10 to 40 m. At 20 km (lone) our 1-2 px band is 0.029 against vv001's 0.064.

In the photos that fine structure is bright bare rock on the ribs against dark vegetation and soil in the gullies (gallery 1112). It is correlated with the topography at 10 to 30 m. Ours comes from:
- the 30 m HLS albedo, which blurs ribs that are 10 to 30 m wide;
- forest patches that are not tied to rib and gully;
- Lambert shading, which at a 62 deg sun gives 0.022 on its own.

Of the terms not on the lead's list, sub-30 m albedo correlated with the 1 m lidar (convex ribs bright with rock, concave gullies darker with vegetation and soil, keeping the 30 m mean, rule 4) is the candidate. It needs the matched-pose renders and the geology and ecology owners: rock is geology's, cover is ecology's and forest1's.

Gallery: 1112.

## With geology rock on (`--rock`, about to be the Valley View default), 2026-12-12

| Run | twin 1-2 / 2-4 / 4-8 / 8-16 px | lone 1-2 / 2-4 / 4-8 / 8-16 px |
|---|---|---|
| base | 0.045 / 0.046 / 0.057 / 0.068 | 0.029 / 0.029 / 0.034 / 0.038 |
| `--rock` | 0.061 / 0.055 / 0.063 / 0.072 | 0.030 / 0.029 / 0.034 / 0.037 |

**Twin (10 to 15 km):** the 1-2 px gap to vv001 (0.064) goes from 0.019 to 0.003, so rock closes 84% of it, and the band is now above vv009 (0.050). The coarse bands rise too (8-16 px: 0.072 against the photos' 0.049 to 0.052), and the rock reads as blotches about a cell wide, not following the ribs.

**Lone (about 20 km):** almost unchanged. The 1-2 px gap goes from 0.035 to 0.034, so rock closes 3% of it.

The sub-cell work (geology-0006) is about rib alignment near and the missing fine contrast far.
