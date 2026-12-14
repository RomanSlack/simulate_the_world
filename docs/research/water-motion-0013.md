# Reading motion across water regimes

2026-12-13, water-rivers-0013. Evaluation clips are in $STW_DATA/eval/water-motion with download URLs in manifest.jsonl. These are external Pexels and National Park Service references for viewing only. No pixels or motion fields go into the engine.

## What the clips show

I reviewed several frames 0.15, 0.5 and 1.3 seconds apart, with a second time window on the longer examples. Values below use the central 60% in each dimension, including any rocks or plants. At 320 by 180 I sampled the nearest frame at 12 Hz from 0.4 to 2.4 seconds. Columns give mean absolute adjacent change in 8-bit grayscale and the percent of pixels whose temporal standard deviation stays below 3. The crops, shutter, camera movement, contrast and magnification vary. These are cues to inspect, never a ranking of realism.

| Reference and review time in seconds | Change | Quiet % | Structure to preserve |
| --- | ---: | ---: | --- |
| [Lily pond](https://www.pexels.com/video/close-up-of-a-water-lily-in-a-pond-17318296/) 0.4, 3 | 0.51 | 95.02 | Coherent blue reflections with little motion outside local disturbances. Thin interfaces around floating leaves. |
| [Wind on a lake](https://www.pexels.com/video/footage-of-a-lake-with-tiny-waves-3751771/) 1, 4 | 5.82 | 44.92 | Skew parallel crests, clear shallows and moving shore contact. |
| [Rocky stream](https://www.pexels.com/video/small-stream-of-water-flowing-between-rocks-10972801/) 1, 4 | 5.77 | 64.58 | Stationary rocks separate dark clear throats. White tongues form where flow squeezes. |
| [Step and pool](https://www.pexels.com/video/stream-flowing-over-rocks-6754982/) 2, 8 | 4.73 | 67.57 | Thin bright ropes around a spilling lip. Bubbles replace each other in one footprint. Ochre bed shows through nearby. |
| [Waterfall](https://www.pexels.com/video/a-waterfall-cascading-through-rocks-4173994/) 2, 10 | 25.46 | 0.22 | Veils tear into strands, holes expose dark rock. Spray leaves the main flow. |
| [Colorado rapids](https://www.nps.gov/grca/learn/photosmultimedia/b-roll_hd12.htm) 3, 9 | 17.14 | 0 | Green mounds obscure the far side. The crest breathes in place while foam clears downstream. |
| [Colorado glide](https://www.nps.gov/grca/learn/photosmultimedia/b-roll_hd11.htm) 4 | 1.44 | 46.78 | Broad canyon reflections survive the small ripples. |
| [Turbid river](https://www.pexels.com/video/a-flowing-muddy-river-5050119/) 0.8 | 2.42 | 42.91 | Warm opaque column still reflects cooler sky. Sparse tracers. |
| [Rain runoff](https://www.pexels.com/video/ground-level-shot-of-water-flowing-on-the-road-4494974/) 0.3 | 11.27 | 29.10 | Thin packets of air in moving sheets. Paved substrate, unsuitable for fitting soil release. |
| Engine flow-26-1 | 16.31 | 3.14 | Nearly the entire crop is moving. Check for missing still islands before adding detail. |
| Engine flow-26-5 | 2.85 | 80.96 | A narrow curtain framed by static terrain. Inspect the sheet itself, especially breakup. |

## Decision

Keep separate drivers. Compare pond shelter and discrete impacts, lake fetch and shore runup, channel discharge and obstacles, and unsupported ballistic sheets at drops. Share time, receiver positions, transmitted bed light and the distinction between surface reflection and suspended matter. The current experiments address two gaps. They do not reproduce all four regimes.

1. A projected water normal cannot occlude the bed. Try a local depth-tested grid over the surveyed channel, with static hydraulic rise near stones, advected vertical motion, crest breakup and short normal waves. [GPU Gems chapter 1](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models) discusses separate geometry and normal scales. The local 8 cm grid covers 25.6 m. It requires an explicit channel patch, uses the existing wake field, and blends to the full-screen pass at the edges. Occlusion is resolved in the river composite only. The wave field is kinematic. No conservation of momentum or crest shadow map is implied.
2. [USGS](https://www.usgs.gov/water-science-school/science/sediment-and-suspended-sediment) and [HEC-HMS](https://www.hec.usace.army.mil/confluence/hmsdocs/hmsum/4.9/erosion-and-sediment-transport) motivate separate supply, transport and settling. Compare the same event on clean stone, a terrain proxy and a prescribed loose stock. Track solids as well as water. Exposure and slope are proxies for availability. The transport coefficients, spectral attenuation and brown mineral color are illustrative and need site measurements. One concentration cannot distinguish glacial flour, organics and clay. A local mixing approximation at an inlet cannot account for long downstream travel or lake residence.

## Review

Runoff 27 showed too much brown on steep rock. Run 30 reduces that stock and keeps the bed visible longer. Bare rock and loose earth now diverge under identical forcing. The edge still lacks rivulets around individual grains. Rapid 29 shows improved contact at stones but too much smooth cream-colored foam and little relief from above. Run 31 is an invalid mesh comparison because the host and shader disagreed about the last two uniform fields. Recheck with 33. Next measure crest occlusion from a grazing tripod, and track foam birth and decay inside a registered crop. For falls, prioritize exposed gaps in the curtain and a landing zone related to the jet trajectory. For still water, collect a second sheltered pond and a matched wind-onset sequence before extrapolating lake settings.

Run 39 adds a short 59 mm modulation in plan coordinates to the existing travel-time field. In the foreground rectangle x 300 to 979, y 370 to 669 at 1280 by 720 over 301 frames, the share of pixels with all channels above 205 went from 5.35% in 29 to 2.38% in 33 and 2.08% in 39. Successive frames changed that classification for 3.56%, 1.94% and 1.79% respectively. The crop includes rocks, highlights and camera motion. It measures white streak prevalence, and cannot tell whether the flow speed or foam fraction is correct. The streaks still read too smoothly at some angles.

In 36 to 38, project the ray displacement published by terrain-micro onto the bed normal. Reduce the film and optical path over protruding grains. This recovers specks of gravel but misses deflection of the flow field around the obstruction. In the lake clip, look for the too-sharp change from the opaque tongue to a more transparent receiver. Next test a short history of inlet flux and directed transport before changing either water color.

## 2026-12-13. Breaks and receivers

The [plunging jet experiments](https://www.sciencedirect.com/science/article/pii/S000925091830037X) motivate separating bubbles in the receiving water from the white skin at the surface. The simulator uses a proxy based on unit discharge times squared normal speed. Concentration falls exponentially over a length derived from velocity and half width. The source and decay constants are visual hypotheses. They have not been fitted to the experiment. The Pexels waterfall example above shows separated droplets, transparent gaps and white foam adjacent to dark rock. It is much closer than our 7.5 m cascade view.

The cameras in runs 328 to 335 look at lidar segments 7389 and 13169. At 7389 the water continues down a 1.7 m drop over 2.1 m. This is a cascade. At 707 (40.646220, -111.779316) the short 2.3 m fall transitions into 1.8 m of nearly flat water, grade 0.03. That is the shallow receiving pool in 342 and 343. Run 338 poses 600 and 700 were below the ground. Exclude them. Run 335 shows the hard cliff material boundary even without river rendering and its extra stones.

The impact test uses a sphere with 71% of the rock long radius, matching the wake estimate. Cache up to four rocks per jet when the obstacle set changes. Test the final tangent of each landing packet. It approximates only the last part of the arc. Mid-flight collision with overhangs remains open. Fine spray relaxes toward wind while heavier drops retain inertia. The mist and air-fragment draw ends after the distance fade at 65 m. The free surface displacement is currently restricted to the explicitly loaded patch with STW_FREE_SURFACE=1 and STW_RIVER_BLOCKS. The fragment model applies on other drawn rivers.

At 1280 by 720, pool pose 100, crop x 430..719 y 400..689. A bright neutral pixel has min RGB above 200 and channel range below 24. Use 8-connected components. From 342 to 343, mean channel range increased 15.98 to 21.01, brightness standard deviation 34.43 to 40.56. Largest connected highlight increased 2148 to 2407 px. This checks the scale of the distracting streak, not foam concentration.

In 346, separate foam, direct glint and sky into red, green and blue respectively while leaving transmitted bed light. Of the bright neutral pixels selected in 343 at the same crop, 100%, 94.4% and 99.2% have red as their strongest channel in 346 at poses 100, 200 and 400. Run 347 resolves small bubbles beyond the mesh cutoff and shares turbulent packets with the mesh and plume. Pose 100 largest patch drops to 325 pixels and the bright fraction goes from 7.33% to 1.57%. Check for overcorrection on a wider stream. The pale foam line on the left of the pool persists. Checked the 347 still scaled to 360, 390, 430, 768, 1024 and 1280 px wide.
