# ADR 0116: One camera for viewing, one neutral camera for scoring

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `camera-optics`, `apps/stw` (exposure, default response), every rendered picture; `bench/mountains` (unchanged, it passes `--clean-camera`)

## Context

The default picture came from the DoRF median of 25 compact and film-era digital curves (atmosphere-0013), metered on whatever the frame showed. It was checked against 92 daylight raw files from interchangeable-lens and large-sensor cameras, each beside the JPEG its own camera made of it (50 scenes held out):

- at the metered exposure the refit below is no closer in total (dE 9.8 against DoRF's 9.6): how bright each camera chose to expose dominates. Colour alone is closer (dE of a*b* 2.8 against 3.9);
- with each scene at its best exposure, which isolates the curve's shape, the refit is dE 3.5 from the cameras' own pictures and DoRF 4.6. This second scoring was added after the first showed no gain in total dE, on the same held-out scenes;
- DoRF makes colour 1.12x too strong, mostly in green (a camera keeps 0.84 of the curve's green but 1.13 of its sky blue);
- it clips 2.7 stops over the meter, where the cameras roll off to white at about 4 stops: sunlit cloud loses its shape;
- its shadows are right (within 1 code down to 5 stops under the meter), so black shade is a scene error, not a camera one.

A meter that averages the frame also changes the exposure whenever the camera turns: towards cloud the land darkens, towards grass the sky burns out.

## Decision

1. **Viewing camera (meant as default, `--photo-camera` until accepted):** `CameraResponse::CameraMedian`, refitted as the median curve of those 92 cameras (scenes lined up in exposure first) plus their chroma by hue, with the measured photo signature of camera-optics-0015 (lens blur off).
2. **Exposure starts from the light and follows the view as cameras do (`--meter light`):** an incident-light reading (dome receptor averaged over headings, ISO 2720, C = 340) sets the exposure. Under broken cloud it takes the mean beam over the cloudy area, so it does not jump when a cloud passes. The frame's own average moves it by 0.75 of the difference within 1.5 stops and in full beyond, and it is developed +0.33 stop over the meter. Both numbers are measured on the same 92 raw files (`tools/exposure_follow.py`): the cameras' own JPEGs follow the frame by 0.75 (90% interval 0.68 to 0.80, the same for bright and dark frames), and where the frame reads what sunlight reads (EV100 14.4, this engine's clear noon) they sit +0.33 stop over the median curve in the 44 sunlit scenes (0.21 to 0.48), +0.38 in all 92 (0.24 to 0.52). The light on each scene is not in the files, so 0.75 includes following the light itself and is an upper bound for following the view. The frame takes over through twilight (sun +2 to -4 degrees) and from 20 to 80 km up.
3. **White balance keeps 0.7 of the light's departure from noon daylight** (`--wb-keep`, shipped on its own as camera-optics-0018). It comes from a blind trial at Blanche ("half way" between no and full correction), not from these pairs: their raws are already balanced and the light's true colour is unknown. `--clean-camera` stays neutral.
4. **Scoring camera (`--clean-camera`):** DoRF curve, frame meter, neutral white balance, no signature, exactly as before. Scores stay comparable. Never compare a viewing picture's score with a clean one.
5. The response is a population median. It is not tuned to any photo or view, and a wrong colour in the scene is fixed in the scene.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A landscape picture style (contrast 1.12, chroma 1.25; inside the cameras' 75th to 90th percentile) | Tried on vv014, the owner view and Olympus from the air: it flatters the sky and exaggerates every wrong green and yellow in the scene. Revisit once vegetation colours match the measured ones |
| Fit the curve to vv014 | One camera and one lens; its sky is bluer than any clear sky can be (camera-optics-0010) |
| Slower frame meter | Still drifts with the view, only later |

## Consequences

- Every default picture changes. Compare pictures only with others from the same camera.
- Snow and pale rock come out brighter and dark forest darker than with the frame meter, by at most 0.71 stop in sunlit snow (0.25 of the meter gap of 1.5, plus 0.33; calculated). The measured gap in snow is 1.1 to 1.3 stops, so part of it stays.

## How we would know we were wrong

- Blind reviewers prefer the DoRF picture on natural views.
- At constant light the exposure moves by more than 0.75 of the frame meter's own swing, or a turn on the spot shows a visible jump.

## State on 2026-12-25

The code is in with the old look as default (`VIEWING_CAMERA` false in `apps/stw`); `--photo-camera` gives the camera of this ADR. Blind reviews of the ten fixed views, old against new on one build: 4 new, 6 old, vv001 a clear loss. By this ADR's own test the default should not switch yet. The level of the new pictures is right against 32 landscape photos; what they lack is range inside the frame (vv001: 1.4 stops from p10 to p90, its photo 2.6), which the raw pairs say is not the camera's doing. Review again when the haze and shade-light work has landed.
