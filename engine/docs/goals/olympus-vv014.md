# Goal: Mount Olympus matches photo vv014

See the [all-distance landscape goal](landscape-continuity.md) for the owner’s 2026-12-19 direction.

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
- **Aerosol:** `--aod 0.07` (lead decision, 2026-12-12, ADR 0035: photo-day measured AOD; in views.json, so render.sh passes it). MERRA-2 via NASA POWER gives 0.07 at 00 and 01 UTC on 2008-06-12 (photo 00:52). Was 0.02 from camera-optics-0012, which fitted the aerosol to the photo's darkest shade lying at or below the aerosol-free path radiance; that floor violation is the photo's encoding (trees-conifer-0031: the engine's haze is within 2-13% of libRadtran on vv009 and vv001), so 0.02 was circular. 0.02 is reported beside 0.07 for one round.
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
- 2026-12-12: scoring aerosol 0.02 -> 0.07 (lead decision after trees-conifer-0031, claude-agent-forest1). The 0.02 had been fitted to the photo's shadow roll-off: the photo's darkest pixels at 2.5-3 km lie below even the aerosol-free path radiance, which no aerosol can explain. MERRA-2 at the photo hour is 0.07. vv014's Y_p5 and Y_p95_over_p5 are flagged low confidence in views.json. 0.02 reported beside 0.07 for one round.
- 2026-12-12: rock class level uncovered, not caused (trees-conifer-0032, claude-agent-forest1). Pinning the class-1 (crowns over rock) cell mean to the measured albedo puts the rock class at 0.97x / 0.99x the photo on vv001 / vv009, and at 0.77x on vv014: the face reads greyer and darker than the photo's pale rock. The same deficit shows with rock off (0.68x, rock1) and does not follow the sun (rock1's moved-sun arm). It is a known view-specific gap (candidates: the 2008 photo's tone curve, haze, view geometry and BRDF per ADR 0036), not a tuning target.
