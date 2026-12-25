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

1. **Viewing camera (default):** `CameraResponse::CameraMedian`, refitted as the median curve of those 92 cameras (scenes lined up in exposure first) plus their chroma by hue, with the measured photo signature of camera-optics-0015 (lens blur off).
2. **Exposure follows the light, not the view (default, `--meter light`):** an incident-light reading (dome receptor averaged over headings, ISO 2720, C = 340) sets the exposure. Under broken cloud it takes the mean beam over the cloudy area, so it does not jump when a cloud passes. A brighter frame moves it by 0.4 of the difference, a darker one by 0.8 (a camera pointed at shade opens up), within 1.5 stops and in full beyond. The frame takes over through twilight (sun +2 to -4 degrees) and from 20 to 80 km up. There is no brightness constant: in the owner view it puts cumulus 1.86 stops over the meter, the median of 36 daytime cumulus photos (p10 to p90 1.58 to 2.44; `tools/cumulus_exposure.py`).
3. **One choice, not a measurement:** white balance goes half of the way from daylight to neutral, so low sun stays warm (`--wb-keep 0.5`). Noon is unchanged. A blind critic preferred 1 (daylight) to 0 (neutral) at 12 degrees of sun; 0.5 itself was not in that test.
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
- Snow and pale rock stay bright and dark forest stays dark, since the meter no longer pulls each to grey.

## How we would know we were wrong

- Blind reviewers prefer the DoRF picture on natural views.
- A walk or flight at constant light still shows the exposure moving by more than half a stop.
