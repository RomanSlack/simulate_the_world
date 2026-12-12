# Goal: the Wasatch hero shot

**Owner goal (2026-12-12):** hill-climb a photographer's best shot of the Wasatch. Most days the range is hazy, bland mounds on the horizon, which is realistic but not punchy. Great photos of it are real too: they come from the right day, hour, air and camera. We get there by simulating those scenarios and cameras, not by faking the light. It is also for posting on X.

Second goal next to the Valley View ([valley-view.md](valley-view.md)), not a replacement. The Valley View stays scored at its 15:00 MDT pose.

## What makes a photographer's shot (all physical, so all simulable)

| Ingredient | Physics | Layer |
|---|---|---|
| Low sun (golden hour, alpenglow, after sunset) | Long cast shadows on ribs and gullies, warm direct light against blue skylight, red transmittance through a long air path | celestial, atmosphere, lighting-gi (range shadows: lighting-gi-0010 horizon pages) |
| Clean post-frontal air | Low AOD (0.02 to 0.04), very clear distant ridges | atmosphere (per-day aerosol from AERONET) |
| Weather | Clouds breaking over the peaks, cloud shadows on the faces, fresh snow on the summits | clouds (ERA5 day), a snow layer later |
| Camera | Telephoto compression (85 to 400 mm), circular polariser (darker sky, less haze glare), exposure for the highlights, the camera's tone response | camera-optics |
| Optional look | A filmic tone curve and grade, as a switchable cinematic mode (camera-optics-0014). It is never used for scoring against photos | camera-optics |

## How we climb

1. Collect 5 to 10 CC-licensed hero photos of the Wasatch with EXIF (date, time, focal length, exposure), for example golden hour on Lone Peak, alpenglow on the Twin Peaks, and post-storm clarity. Save them under `$STW_DATA/refs/hero/`, with notes in a manifest.
2. Solve each photo's pose as for vv014 and the valley set, and save the engine G-buffer pairs (docs/research/09).
3. Set the scenario from data: the date and time from EXIF, the AOD from the nearest AERONET day, and ERA5 clouds for that hour.
4. Score the mountain region with the valley scorecard (valley-view/0004), then climb the gaps layer by layer.
5. For posts, render the matched views with the same camera plus the optional cinematic look. Caption them honestly: "live engine, matched to <photo>, cinematic look on/off".

## First checks

- Render the owner view at 15:00, 19:45 and 20:30 MDT to see how much of the "dull" look is the hour. Started 2026-12-12 (lead).
- Cumulus seen from above against the vitrine renders (clouds-0015).
