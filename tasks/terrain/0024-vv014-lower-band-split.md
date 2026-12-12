---
id: terrain-0024
layer: terrain
title: "vv014 lower band too dark and olive: split albedo vs lighting"
status: done
owner: claude-agent-colour2
branch: terrain/0024-vv014-lower-band-split
claimed_at: 2026-12-11
depends: [terrain-0022]
metric: vv014 lower band radiance ratio to lit terrain (r/g/b), ours 0.75/0.84/0.85 vs photo 0.85/0.90/0.86
---

## Goal

forest1 (trees-conifer-0019) measured the vv014 lower vegetated band, with no forest drawn, against lit terrain in the same frame. In radiance at fixed exposure it reads 0.75/0.84/0.85, against the photo's 0.85/0.90/0.86: darker and more olive than the photo's bright yellow-green maple and oak. Find out how much of that gap is albedo and how much is lighting, with numbers, before changing anything.

## Work

- Albedo: compare June HLS with MODIS for those cells; check the communities that terrain-0022 left uncorrected (oak, mesic conifer, shaded aspects); compare mid-June phenology with the photo date, 2008-06-11.
- Lighting: sky visibility, bounce light, the sun at 21 deg.
- Tool: `layers/trees-conifer/tools/canopy_band.py` (branch trees-conifer/0019-rock-stand).

## Acceptance

- The split is reported to the lead with numbers. No fix lands before the lead has seen it.

## Result (2026-12-11): no albedo change needed

Renders: live engine (L40S), trees-conifer-0019 head, solved vv014 pose, `--exif 11,0.008,100 --trees --no-forest`, lidar v4 pages, before white balance (`--wb d65`). Tools: `tools/vv014_split_shots.sh`, `tools/vv014_matched_band.py`.

| lower band, r/g/b | engine | photo |
|---|---|---|
| green / lit, each image's own masks, rock on | 0.56 / 0.71 / 0.72 | 0.85 / 0.90 / 0.86 |
| same, rock off | 0.93 / 0.97 / 0.97 | |
| rock class share of the band | 19% | 4% |
| green / rock | 0.32 / 0.47 / 0.47 | 0.31 / 0.42 / 0.35 |
| green / lit on the photo's masks | 0.87 / 0.92 / 0.92 | 0.81 / 0.89 / 0.83 |

- The own-mask gap comes from the lit reference, not the vegetation: the engine classes 19% of the band as bright rock (photo 4%), and 9% of the photo's green pixels are rock in the engine. On the photo's own pixels our vegetation is 7 / 3 / 11% brighter relative to lit terrain than in the photo.
- Albedo: v2-june (MODIS only), v3-june and v4-june change these ratios by 0.01 or less. Lighting: `--no-sky-bounce`, `--no-sky-vis`, `--no-sun-vis` change them by 0.01 or less.
- White balance: per-channel gains cancel in these ratios (d65 and AWB give the same matched numbers); AWB only moves the classifier (rock class 28% vs 19%).
- Not measured: absolute brightness (the photo exif is about 4x off the engine), phenology 2008-06-11 vs mid-June (not needed with no vegetation deficit).
- Follow-up for geology (rock exposure in the lower band) and trees-conifer, not terrain. Gallery 1006.
