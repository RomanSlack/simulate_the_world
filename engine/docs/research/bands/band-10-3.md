# Wavelengths from 10 m to 3 m

2026-12-25, lane `band-10-3`. At 1080p and 60 degrees one pixel is 0.97 mm per metre of distance, so this band is
2 to 10 pixels wide from 1 to 2 km and 10 to 30 pixels at 300 m: it decides whether a face reads as rock or as cloth.

## 1. What draws here today (read from the code, not run)

Merged code is `origin/swarm/2026-12-25` as of 00:20. Fade: ADR 0010 weights, full above 4 pixels per cell, gone under 2.

| Ground | Relief | Colour | Kind |
|---|---|---|---|
| All, inside the lidar | L23 pages, 1.2 m cells (549,474 pages), Catmull-Rom, `terrain.slang:351`. Normal tiles carry it to the pixel up to about 1.2 km, coarser means beyond. | 30 m albedo pages: nothing under 60 m. | Relief is measured. Colour is **nothing**. |
| All, outside the lidar | `refine_noise`, `terrain.slang:358-390`: one Gaussian octave each at cells of about 2.4, 4.9 and 9.8 m. RMS 0.085, 0.18, 0.37 m at 35 degrees, falling with slope to a tenth. | the same | **Plain noise**, the same in every direction |
| Rock | shading only: 4 m blocks, `rockface.slang:270`: height range 0.8 m, tilt 0.16, all times `busy` (0.26 on quiet slabs, 1 in broken rock). Levels are 32, 16, **4**, 1 m: a factor of 4 is skipped, 8 m has no level. | the same blocks' tone +-10 %; 8 m noise in iron 0.14 (`:269`) and in crust | Structure, one block owns relief and colour. It does not know the relief of the pages. |
| Rock edge | 2.4 m mask cells from slope, `rock.slang:589`, frayed by blocks of 2 and 0.5 m | rock against soil | Structure from slope. geology-0006 found slope alone places bare ground no better than chance. |
| Soil | `materials`, octaves w 10 and 11 (4 and 8 m cells), `materials/src/lib.rs:131`: slope 0.043 rad each | SD 0.08 each | **Plain noise. Relief and colour are drawn from two different seeds** (`STREAM_RELIEF`, `STREAM_ALBEDO`), so they cannot agree. Only with `--materials`. |
| Talus | blocks up to 9 m as geometry (`talus.rs:11`), few over 3 m; else as soil | tone per block | Structure for blocks, noise for the sheet |
| Turf | nothing of its own | grass density at 4.9 m, one seventh of the patch field (`grass.slang:284`); steppe patches from 4.9 m (`steppe.slang:458`); alpine: 8 m noise and 4 m scrub clumps (`alpine.slang:197, 236`) | **Plain noise** |

Waiting on branches: `slopes` (ADR 0104) draws brush crowns at 4 m and rills at 16 m, as noise averaged down the fall
line. `slopes-b2` (ADR 0172) has soil depth and wetness from the relief in 9.5 m cells and below that `fray`: value noise
at 9.5, 4.8 and 2.4 m that does not look at the ground. `terrain-b` replaces the blocks by `joints.slang` (6 m blocks, real joint
sets). `scout-landform` and `terrain-a-b2` rebuild pages; their 4 to 16 cell octaves are 22 to 30 % low on Olympus.
The `form-*` lanes add relief from 32 to 0.5 m and say nothing about colour.

**Emptiest: soil and turf on slopes.** Rock has structure here. On soil the relief is measured but the colour is noise that
ignores it, and outside the lidar both are noise that ignore each other.
