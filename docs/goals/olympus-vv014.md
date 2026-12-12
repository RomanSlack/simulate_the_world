# Goal: Mount Olympus matches photo vv014

**Owner goal (2026-12-11):** "if we can just hill climb to that state in the simulation we are golden in terms of how the trees should look and the rock and lighting." The target is the real photo `$STW_DATA/refs/valley-view/photos/vv014.jpg` (Wikimedia, "June 2008 - Mount Olympus Utah", Jeff McGrath, CC BY-SA 3.0; Nikon D80, 55 mm, f/5.6, 1/125 s, ISO 100, 2008-06-11 18:52 MDT, sun about 21 deg). This is a long climb (hours to days): it stays open until the side-by-side cannot be told apart. It is the mountain-scale half of the Valley View goal ([valley-view.md](valley-view.md)).

## What the photo shows that we do not (lead's gap list, gallery 1024)

| Gap | Photo | Engine today | Owner |
|---|---|---|---|
| Camera pose | unknown; no GPS | guessed (40.656, -111.835, heading 92): wrong angle (owner, 2026-12-11) | terrain-0018 (lidar1): resect from the skyline against lidar |
| Shape | 600 m quartzite face, ribs, cliff bands, a deep shaded couloir with snow | rounded domes from Copernicus 30 m | terrain-0018: viewshed lidar pages v4 |
| Rock | pale grey-tan quartzite on everything steep: ledges, slabs, scree | no rock exposure; the face is grass-tan | new task: rock exposure and rock material from slope, lidar and geology |
| Trees | continuous dense conifer and maple on lower slopes and in draws, individual spires visible, trees in cracks on the face | patchy fbm stands on tan, blobby edges | trees-conifer (stand shader) |
| Lighting | hard cast shadows from ribs, the couloir in deep shade, warm low sun, strong shading contrast (p95/p5 12 to 31) | no terrain cast shadows on distant slopes, no sky occlusion; p95/p5 2.2 to 3.1 | lighting (shadows, sky occlusion) |
| Sky | deep saturated blue | paler | atmosphere and camera, after the rest |

## Measured, at the solved pose and the photo's time

Every score is taken at the resected pose, the photo's time (2008-06-12T00:52Z, or the same sun position on 2012-06-25), and the photo's FOV, against vv014 with masks for sky, rock face, forest, and the couloir.

**Scoring settings (lead decision, 2026-12-12):**
- **Aerosol:** `--aod 0.02`. camera-optics-0012 found the photo's darkest shade at or below the aerosol-free path radiance at its DEM-traced 2.55 km, so the day was nearly aerosol-free. The `--stand` default stays 0.05.
- **Lens:** `--lens-vignetting -0.8226,0.6387,-0.2484`. This is the measured falloff of the Nikon AF-S DX 18-55mm f/3.5-5.6G VR at 55 mm f/5.6, from lensfun `slr-nikon.xml` (camera-optics-0013). The EXIF max aperture of f/5.7 at 55 mm fits an 18-55. Of the 18-55 versions, only the VR has vignetting data in lensfun.

- Silhouette and ridge-line error (px) vs the photo.
- Per-region CIELAB mean and spread (rock, forest, shade, sky).
- Shading contrast p95/p5 and the cast-shadow mask IoU vs the photo's shadows.
- Texture: local contrast at 2 to 32 px, dark-stand fraction, rock/forest fraction.
- Owner score 1 to 10 on each side-by-side, logged below.

Every iteration produces a side-by-side (engine | photo | 3x crops) in the gallery, so the owner can watch the climb.

## Every scale

Owner (2026-12-11): "we want up close and far away really nice mountains". The same rock, forest and light must hold from 25 km down to standing on the face (1 cm), one field per property, consistent across scales (rule 4). Views checked every step: vv014, the owner view, dive-orbit-to-summit frames 3300 to 5300, and a stand on Olympus's west face.

## Log

- 2026-12-11: goal set by the owner after gallery 1024. Pose found to be a guess; resection assigned to terrain-0018.
