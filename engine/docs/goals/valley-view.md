# Goal: the Valley View

**Owner goal (2026-12-11):** stand in the middle of the Salt Lake Valley, look south down the valley with a human field of view, and hill-climb that view until it cannot be told from reality. Walk and look around freely, live, at no less than 24 FPS.

## The scene

| | Value | Why |
|---|---|---|
| Standpoint | 40.701214 N, 111.858794 W (about 3300 S and 1300 E, Millcreek), eye 1.70 m above the ground | Owner's choice (2026-12-11): a view they see every day. Replaces the first spot (40.7036 N, 111.8910 W), where a graded rise blocked the view south |
| Look | heading 156 deg (from the owner's Google Maps compass, about +-3 deg), pitch 2 deg | Toward the Wasatch: Twin Peaks about 136 deg, Lone Peak about 155 deg (centre), the valley opening south to Point of the Mountain on the right |
| Date and time | 2012-06-25 21:00 UTC (15:00 MDT) | Clear summer afternoon with scattered clouds. The ERA5 clouds already come from this day (SLC cloud fraction 0.21 at 18 UTC); the 21 UTC hour is to be ingested |
| World | Natural Present (ADR 0004): no city | Valley floor east of the Jordan: grass dominated with basin big sagebrush on drained flats, basin wildrye on moist bottoms, cottonwoods, box elder and willows along Mill Creek and the Jordan (layers/ecology/README.md) |
| Air | Clean natural summer air: no human pollution (owner, 2026-12-11), natural dust and biogenic aerosol only, AOD at 550 nm roughly 0.04 to 0.08 | Natural Present has no humans; deep blue zenith, Lone Peak (21 km) crisp with a slight blue veil. Haze and sky references must be from very clean, high-visibility days |
| Grass look | Native bunchgrass (bluebunch wheatgrass, needle-and-thread, basin wildrye on moist ground), not today's cheatgrass; near-continuous cover from a standing eye, 30 to 90 cm, grey-green with golden-tan heads (owner, 2026-12-11) | References: `$STW_DATA/refs/valley-view/grass/targets/` (44 CC photos, East Butte ID series as the primary analog). Grass v1 was rejected as far too sparse |
| Field of view | 40 deg vertical (66 deg horizontal at 16:9) by default, adjustable | Matches a phone main camera (about 26 mm equivalent), which is what reference photos are taken with |

"Human eye" is taken to mean "a photograph a person would take standing there". A screen cannot show the sun's luminance or the eye's adaptation range, so the measurable target is a photo. Eye-like adaptation stays camera-optics' job (ADR 0013).

## The goal, measured

**North star (indistinguishable):** a blind two-alternative test. Show an engine still and a real photo of the same kind of view side by side; the observer picks the real one. At least 3 observers (the owner included) and 100 or more trials, correct at most 55% of the time. Until then, the owner scores each gallery iteration from 1 to 10.

**Component scores (climbed in parallel, each against measured references):**

| Component | Metric | Owner |
|---|---|---|
| Sky | luminance and chromaticity against elevation and azimuth vs a measured or reference-model sky for the date and time (ΔE2000 p95) | atmosphere |
| Sun | disc and aureole radiance profile; direct and diffuse illuminance at the ground vs measured clear-sky values | celestial, atmosphere |
| Haze | contrast of each range vs distance (Oquirrhs 15 km, Wasatch 8 to 12 km, Traverse 25 km) vs reference photos at known visibility | atmosphere |
| Clouds | cover fraction and base height vs ERA5 at 21 UTC; cumulus shape and lighting from the ground scored by the realism judge | clouds |
| Grass and ground | realism judge set metrics (bench/judges, research 06) vs natural-analog grassland photos; blade height and cover vs ecology data | grass, ecology, materials |
| Trees | judge set metrics vs riparian cottonwood photos; crown size, gap fraction vs measured | trees-broadleaf |
| Camera | exposure and tone curve vs photos (camera-optics-0003) | camera-optics |
| Whole view | judge set metrics on 30 or more stills along a walk vs a reference set of Salt Lake Valley and natural-analog photos (`$STW_DATA/refs/valley-view/`) | lead |

**Performance (ADR 0019):** p99 frame time at most 41.7 ms (24 FPS) at 1920x1080 on the RTX 4070 SUPER while walking and turning (scripted `valley-walk` path), aiming for 33.3 ms (30 FPS) so there is headroom. No pops (ADR 0010 pop gate).

## How we climb

1. Every iteration renders the same views from the **live engine** (`apps/stw --stand ...`) and posts a side-by-side contact sheet (render vs reference) to the gallery with the scores.
2. One component per agent, one metric per change, every attempt logged in the layer's `experiments.jsonl`.
3. The weakest component gets the next agent. Today that is the near field: there is no grass, no tree and no near-ground detail in the engine.

## Known problems (2026-12-11)

- The 1 m lidar bare earth under the valley floor (South Salt Lake, Millcreek) still has graded house pads, streets and freeway embankments (S15 gap 6). The foreground must be un-humaned before ground realism can be judged (terrain task).
- Grass, trees and shrubs exist only as spikes (S12, S13, S14), not in the engine.
- Clouds look like flat slabs with vertical walls from the ground (S15 finding).
- Real photos from this spot today contain a city and, in December, snow. Grass and trees are judged against natural-analog photos; mountains, sky and haze against valley photos with the city masked.
