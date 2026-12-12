# Goal: the Wasatch from the valley matches photo vv009

**Owner priority (2026-12-12, via the lead):** all effort on the Valley View looking at the mountains. Run it like vv014 ([olympus-vv014.md](olympus-vv014.md)): one primary reference photo, a solved camera pose, a matched live-engine render at the photo's time, and a score we climb against.

- **Primary:** `$STW_DATA/refs/valley-view/photos/vv009.jpg`. Draper rail corridor looking east at Lone Peak's cirque wall, about 12 km away. It is crisp, from July, and shows the Lone Peak granite in detail. Wikimedia, An Errant Knight, CC BY-SA 4.0. Sony DSC-H300 at 10.8 mm. EXIF 2016-07-06 14:36:29, read as MDT, so 20:36 UTC.
- **Second:** `vv001.jpg`, West Jordan City Center TRAX looking ENE, with Twin Peaks large at about 20 km. Same author and licence. Sony DSC-H2 at 19.2 mm. EXIF 2015-07-05 17:21:50, read as MDT.

## Scorecard (bench/mountains)

One command per view, from the repo root:

```sh
bench/mountains/run.sh vv009 NAME [extra stw flags]
```

This renders the live engine (`apps/stw --stand`) at the view's solved pose and time on the pod. It then scores the render locally against the photo and writes `out/mountains/NAME/vv009.{json,jpg}`; the jpg is the contact sheet (photo, render, scored region).

**Pose.** `bench/mountains/resect.py` runs terrain's skyline resection (`layers/terrain/tools/resect_photo.py`) against the 5 m lidar DEM. It uses a skyline finder that works on hazy blue ridges, where sky and mountain differ only in brightness. The solved pose and the region are kept in `bench/mountains/views.json`.

**Region.** Mountains only. The view's polygon runs from the skyline to the mountain foot, with the city and valley floor out. Excluded polygons cover trees, walls, roofs and poles in front of the mountains, plus the photo's sky and thin wires (found automatically). The same pixels are scored in both images.

**Scores.** Decoded to linear, with Rec. 709 luminance Y and CIELAB:

| Score | Definition |
|---|---|
| Luminance | Y p5, p50, p95 (and L*) |
| Contrast | Y p95/p5 and std(Y)/mean(Y) |
| Chroma | mean C*ab, a*, b* |
| Gully/rib contrast | std of the luminance band-pass at 4-16 px and 16-64 px over mean Y; plus the aligned structure correlation of photo and render band-pass (the same ribs light up) |
| Haze | per distance bin (DEM ray-cast from the pose): mean Y, std(Y)/mean(Y), mean C* |

## Log

- 2026-12-12: goal set (lead, from the owner's priority change). forest1 builds the scorecard: vv009 pose first, then vv001.
