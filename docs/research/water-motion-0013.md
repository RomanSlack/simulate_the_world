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

### Full-height river cliffs

[Stewart Falls](https://waterfallrecord.com/2019/07/25/stewart-falls-utah/) shows lateral spread in flight, a bright dense lip, a partly transparent lower fan and a mist line across the receiving pool. [Upper Provo](https://commons.wikimedia.org/wiki/File:Upper_Provo_River_Utah.jpg) shows distinct dark steps, short broad jets and a foreground pool. Local evaluation references are in $STW_DATA/refs/flow/cliffs, photos 3 and 1. These are comparisons of form. They do not establish discharge or the location of a simulated shot.

Run 351 queried the live level-22 height contract at 28 longitudinal positions on 291 steep segments. D8 segment 51868 has 6.4 m width and 21.7 m nominal drop. The old straight slope intercepts the jet after only 2.34 m vertically. The terrain goes from 1658.18 to 1633.02 m and is already near the bottom halfway along. Run 352 resolves the exposed arc. However, profiles in 357 showed an upstream rise from 1655.39 to 1663.39 m. The site is near [Mountain Dell Dam](https://www.loc.gov/item/ut0049/). Treat 51868 as a geometry stress test only. A terrain correction would have to restore a downhill channel before claiming a natural headwater. Runs 354, 356 and 358 tried cliff support using the bank clast mesh. Rejected all three. Detached boulders, overly broad contiguous faces and implausible stacking respectively.

Prefer the LiDAR chain starting at 40.564680, -111.718390. Segments 14446 and 14447 drop 9.6 and 6.0 m over runs of 7.4 and 5.6 m. A narrow dry stripe between the two in 360 motivates testing grade-dependent survey tolerance. Check from above and across the slope. Keep solid stone occlusion separate. Run 359 pose 300 is below terrain.

In 360 and 361 at pose 0 sample rows 290..413, columns 590..684. Count neutral pixels with blue over 95 and max RGB minus minimum below 14. The longest run of rows containing fewer than five such pixels goes from 46 to zero. This is a visibility proxy for the bare gap, not proof of water conservation. Compare 364 to 365 pose 100 (rows 225..356, columns 635..744) under the fivefold flow experiment. The gap from mesh occlusion goes from 12 to zero. Repeated heights on the two sides of a ledge are not enough to identify the local rise.

Run 362 uses the default network. Runs 363 to 365 used a temporary evaluation network with discharge times five, width times 5^0.170 and mean depth times 5^0.284, velocity by continuity. This extrapolates a regional relation in time and is not a reconstruction of a flood. Rejected for production. The area test on reach 2954 measured 162.033 vs 159.652 m² (1.49% error exceeds 1%). No change to the gate or the default network. Exclude 362 and 363 poses 0 and 200 because of negative camera clearance.
Checked the 368 pose 100 engine still at 360, 390, 430, 768, 1024 and 1280 px widths. Reproduce the camera with layers/water-rivers/tools/cliff-receiver.path.toml. Use STW_RIVER_BLOCKS=40.564680,-111.718390 and STW_FREE_SURFACE=1 with --rivers.

## Large river lip and detached curtain, 369 to 377

369 and 374 are short, wide controls. The new eight-point cross-section redistributes the existing discharge using a bounded depth proxy. At each of eight sample centres the flow weight scales as depth to the 5/3 power. This assumes approximately common slope and roughness within a section, then normalizes the eight weights. The test covers the discrete sum. Screen coverage, entrainment and animated droplets remain visual approximations. 370 to 371 also fixes a projection bug. Previously only the fragment world position and emitted fragments followed the parcel offset. The rasterized sheet itself followed the old arc.

On the Mountain Dell geometry test, compare the lower fan in 353 vs 372, frame 0 at 1280x720. Use rows [490,590), columns [580,744), blue above 135 and RGB range below 30. Span from p05 to p95 of x went from 93 to 130 pixels. 373 let go of the droplets too early, leaving blue standard deviation virtually unchanged, 31.70 to 31.71. In 375 late separation and a diffuse contribution between strands reduced it to 23.37, span 132 px. This measures contrast between strands, not realism by itself. We retain 192 fragment quads and let one in three form mist in flight for tall drops.

In 375 pose 100 the apparent second waterfall on the cliff is the receiving film. The old attenuation only starts 6 m upstream of impact and misses most of the wall. In 376 use the throw and distance remaining instead. Rows [380,535), columns [542,588) contain 14.95% then 0% near-neutral pixels (blue over 92, RGB range under 17). Shift columns to [650,696) on the main curtain and measure 78.81% then 78.79%. This site still has a stretched wall and a discontinuous upstream surface. Do not use it as evidence of a complete natural river.

## Intermediate ledge, 380 to 388

At pose 100 of 380 compare mean RGB over columns [733,792), rows [149,235) of the 1280 x 720 image. The water on the ledge averaged 69.87 out of 255. Retaining scattering between foam packets in 381 gave 85.14. The rock reference [485,583) by [143,224) stayed at 47.07. Check the sharp edge on the second lip by averaging RGB across columns [694,759) for rows [220,267). Take the maximum absolute difference four rows apart. It was 50.43 in 380, 37.67 in 381, 37.84 in 382 (rejected), and 15.54 in 384 with a displaced crest and unchanged landing. Inspect the other angles too, the metric alone could favor a blur.

Shallow control, 383 to 387, pose 500. In columns [614,730), rows [300,385), blue over 140 and RGB range under 25 covered 74.9% then 12.3% after allowing thinner strands to show more of the stone. The pool [419,616) by [507,620) went from 72.0% to 66.2%. Scaling in-flight mist separately in 387 had no measurable effect on either crop. Removed that adjustment. Some low-flow water still appears too milky.

## Cliff receiver, 391 onward

The [plunging jet experiment](https://www.sciencedirect.com/science/article/pii/S0894177712001598) describes initial cavity formation and continuing air entrainment. [Shi et al.](https://staff.civil.uq.edu.au/h.chanson/reprints/Shi_et_al_hiwe_2017.pdf) distinguish air in the falling jet from air entrained at impact. This motivates separate scattering terms. Neither reference calibrates the dimensions, frequencies or opacity used here. Treat these as approximations to test visually.

Run 391 moves the local mesh origin to 40.7504862,-111.7215046. The 6.4 m channel is flat downstream of the drop. A linear opacity taper over the last 6% of time began about 2.5 m above a 21.7 m receiver for a horizontal launch. The shader now uses vertical distance left on the average arc, limiting the taper to 42 cm. In the 1280 x 720 pose 0, columns [501,744), rows [410,450), blue above 140 and RGB range below 20 increase from 18.5% to 62.1% (391 to 392). The next strip at [490,530) stays near 24%.

Run 393 adds a depression and an outward moving wave in the opt-in mesh, using the spare state component for distance from the source. An isolated evaluation with source 0.97, decay length 2.63 m, depth at least 0.407 m, zero noise and maximum mesh weight gave -11.1 cm at impact, +0.3 to +10.4 cm at 58 cm and about ±1.2 cm at 4.5 m. Displacement from other waves is additional. One cycle takes 0.8 s, 2560 cycles per wrapped engine clock. This is a traveling profile with a stationary forcing term. It does not solve Navier-Stokes or conserve the volume of a closed basin.

394 scattered too much light downstream. The mean RGB in the [650,690) strip changed from 91.44 in 393 to 106.31. The stricter threshold in 395 measured 91.25 but weakened the near strip too. Check native frame 396 against both.

In 396 the [490,530) strip reached 55.6% bright neutral pixels versus 28.8% for 393. The [650,690) mean RGB was 91.12. Compare at the same camera and time of day. Other camera angles and light can change both measures.

## Wet margins, 399 to 404

Project one bounding quad per energized fall. Reconstruct the opaque hit in 3D, relative to the toe. Only shade hits in the spray volume. A stable noise field varies coverage over stone. The wet film attenuates diffuse light and adds a grazing sky reflection estimated from the depth gradient. This is a steady wetting model. There is no accumulation history and it cannot distinguish a leaf in spray from the rock beneath it.

The first 399 pass rejected all hits below nominal water level, including much of the visible shore. 401 and 402 allow up to 75 cm of survey tolerance outside the channel. Compare 396 and 402, 1280 x 720, frame 0. Mean RGB left bank (x 370, y 420, 76 x 80) 99.78 to 86.61 and standard deviation 25.37 to 27.14. Right bank (816,418,102,82) 143.41 to 138.85. Dry control (120,388,112,107) 109.97 to 109.66. Open water (580,585,135,105) 95.17 to 96.44. Automatic exposure means a change to one patch can move other values. The performance comparison uses a rebuilt b7772724 before wetting.

## Waterfalls beyond 180 m

Use layers/water-rivers/tools/cliff-distance.path.toml, frames 0 to 600 at intervals of 100, 1280 x 720, UTC 2012-06-25T20:00. The cameras stand 85, 135, 175, 190, 260, 460 and 760 m along channel, offset laterally by one quarter of this distance. They narrow the lens as distance increases. These are geometry controls at the dam. Terrain defects upstream remain visible.

In columns [590,735), rows [285,425), count rows containing more than five pixels with blue above 120 and RGB range below 20. Run 406 gives 140, 140, 0, 0, 0, 0, 6. Runs 407 and 408 give 140 throughout. 408 adds conservative frustum rejection and filters narrow threads. The distant draw drops 368 particle quads per instance above 180 m. The sheet uses the smaller dimension of nominal width and height, divided by the pixel angle. Fade at about four pixels to one, retaining the old minimum range for small drops.

At 40.564680,-111.718390 compare the regular 413 and trial 412. The latter keeps width fixed while scaling flow by three, depth by 3^0.6, speed by 3^0.4 and recomputing surface heights, Froude and integrated phase. Both networks passed 16 river tests including projection checkpoints and area coverage. The trial assumes confined banks and no overbank storage. Evaluation only, no change to runtime data.

### 414 to 425 | Cliff material
Adding relief alone barely changed the near bank. Aggregate grass hid it. Preserve blades but attenuate interspace canopy on exposed slopes, use mineral chroma and separate bedding from joints. In 1280x720 stills the RMS of the difference between 2 and 10 px Gaussian blurs of mean RGB rose from 7.52 to 9.75 on the cascade bank (405 to 422, x371:561 y407:600), 3.71 to 9.60 and 2.68 to 9.37 on two stress walls (408 to 421). Sky stayed 0.18. This measures contrast, not realism. The rounded terrain above the drop remains conspicuous. Inspected 425 at 360, 390, 430, 768, 1024 and 1280 widths.

### 426 to 434 | The receiving plane
For a resolved cliff, project the final velocity onto the tangent plane's normal at first contact. On the coarse ramp this reduces to the previous gT/2 times the cosine of the slope. On a level pool the entire vertical velocity contributes. Use the same tangent for flight dispersion and spray birth. At 51868 the coarse end is 1633.51 m against a bed at 1633.02 m and mean channel depth 0.337 m. Simply levelling the fan revealed daylight beneath some strands. Bound the waterline by the local depth. The renderer still cannot reconstruct a submerged basin from dry topography.

Compare pool pose 0 at 1280x720, x [501,744), y [450,490), blue over 140 with RGB range below 20. The bright neutral fraction was 62.5% baseline, 40.6% with the new tangent alone, 51.4% with bounded waterline and 88.4% with the low spray. Two strips 80 px above and below changed from 75.2 to 47.4% and 2.6 to 6.2%. These numbers locate the bright band. They cannot verify droplet motion. The low line at the foot of [Stewart Falls](https://waterfallrecord.com/2019/07/25/stewart-falls-utah/) guided the spray. Rock-hit packets keep their normal-dependent deflection.

### 435 to 443 | Rock behind a tall jet
The [Lower Calf Creek Falls view](https://therestlessbeans.com/hiking-lower-calf-creek-falls/) shows a dark, streaked wall behind the water, an irregular wet fringe and bright water in front. This is a visual cue for contact. The simulation does not infer mineral varnish or vegetation from present flow. The existing pool film uses scene depth. Extend the same projection up the reach chord and taper both across the wall and with separation from it. Filter fine lines by screen footprint.

Auto metering shifted about 0.1 EV between 435 and 436 at the side. Repeated 438, 439 and 443 at f/8, 0.0026 s, ISO 100, D65. Compare pose 200 in 438 and 443, 1280x720, rows [305,505). Mean RGB in columns [680,720) behind the curtain fell from 94.0 to 64.2. A control at [800,840) stayed 113.1. Mean absolute differences of grayscale levels in the leftmost 15% were 0.023, 0.014 and 0.036 across the three poses. This tests containment only. The curtain itself still resembles a narrow white strip from this angle.

### 444 to 457 | Side profile
Estimate the critical share of speed squared from unit discharge and the fitted launch speed. Multiply only that share by the local discharge ratio to the power 2/3. Limit changes in reach, keep the local impact plane, and apply the same displacement at packet birth. Widen the angular distribution of peeled fragments and stretch the still-coherent packets by projected velocity. This approximates tearing without adding geometry.

In the fixed 1280x720 side camera 200, measure rows 260 through 539 in a 230 px window centered at x = 712 minus 0.285 times the row. Select mean RGB over 141 and range under 16 within 85 px of the median selected column. Between first and last selected column count interruptions of at least three pixels and mean absolute horizontal brightness differences. From 443 to 452 mean interruptions per row went from 0.24 to 0.59 and mean difference from 2.50 to 3.23. Frontal pose 0 centered at 651 retained all 280 rows. These stills do not validate temporal stability. A stronger pulse in 453 erased most of the separation.

[Adams Canyon](https://www.roadtripryan.com/go/resources/content/utah/wasatch/adams-canyon/user-submitted/ryancornia-1536613781959.jpg) shows a spray fan redirected off a shelf, then several long narrow jets reaching separate patches of whitewater. The evening triple-flow test 455 shows a remaining discontinuity. The airborne jet receives direct sun even where the gorge is in shadow. Pose 0 is underground and excluded.

### 458 to 469 | Shadow on an airborne curtain
At fixed 14 EV and 00:55 UTC the whole jet was bright except for the leading edge and the ledge. Substituting a per-fall terrain skyline in 458 shaded the jet, but the water surface still got sun from light.sun_vis. The intermediate combination in 463 depended on the warmup. Removed the CPU skyline. No new azimuth interpolation or uploads remain.

In 466 and 467 project the same geodetic segment start 14447 into the raw 768x432 sunset views. At 72 warm frames per camera the 11 by 11 mean sun visibility around the ledge was 1.000 and 0.758 for views 100 and 400. At 260 both were zero. The engine streams terrain horizon pages over many frames. Compare the shader using converged shadows.

468 and 469, 1280x720 and 260 warm frames per camera. For x in [500,845) compute each row's 95th percentile mean RGB, smooth vertically with a ten-row box, then take the 95th percentile of absolute differences ten rows apart, starting at y 130 through 510. The jump dropped from 51.5 to 6.9 levels for pose 100 and 38.9 to 5.4 for pose 400. This checks continuity under constant shade, not shadow boundary accuracy. Direct visibility of rock behind the jet is still a proxy. A detached jet in front of distant scenery falls back to the local face response.

### 470 to 479 | Early ridge shadows in the waterfall gorge
Use layers/water-rivers/tools/cliff-receiver.path.toml for the first camera and the second pose at 40.56481072, -111.71862319, 2149.27 m, heading 122.25, pitch -3, vertical field 52 degrees. The test samples the last eight warm frames with STW_DUMP_LIGHT=8. Compare 768x432 raw sunvis.f32 values including sky pixels, mean absolute error per frame. At 00:55 UTC, 72 warm frames against a 260-frame control, full-frame error fell from 0.9147 and 0.7418 to zero. Both warmed reference images are in full shade. A mixed-light control is necessary. The budget for uploading and marching shadow pages stays the same.

At 16:50 UTC with clock rate zero, compare 477 and 478 at 72 warm frames against 479 at 260. Wider view error stayed 0.3437. Close error fell from 0.3314 to 0.0071. 484 and 485 moved two view targets ahead of other center levels. Mixed-light errors were 0.3437 and 0.0068, an insufficient gain for more scheduling logic. Retain camera column first. The 72 frame evening camera in 474 remained about one stop darker than 462 at all six sizes because metering still adapts.

### 476, 486 and 487 | Loose stones in the falling sheet
The mean reach slope for segment 14446 is about 0.06, but its endpoints drop 9.6 m in 7.4 m. The block generator used the mean for both rock support and the local wet line. Use endpoint grade to limit support and orient the wet line. Keep the existing reach-energy scaling.

At 1280x720 in pose 0 of the high-flow ledge study (40.56476175, -111.71850462, 2149.28 m, yaw 127.24, pitch -8.55, vertical field 53 degrees), count dark pixels in x [492,798), y [0,244) with mean RGB under 65. The count fell from 993 to 216. Of those, pixels where blue exceeds red by over 14 fell from 530 to 46. The three connected blue groups of at least 40 pixels disappeared. Some small shadows remain by the left edge. The off-stream control x [28,148) y [0,230) changed from 103.527 to 103.113. This measures visible interruptions and does not establish that any particular stone was floating. Checked 487 against 446 to confirm that the pool banks still have stones.

### Deflection on the step

[Adams Canyon](https://www.roadtripryan.com/go/resources/content/utah/wasatch/adams-canyon/user-submitted/ryancornia-1536613781959.jpg) shows a short lateral burst at the intermediate shelf and coherent streams separated by exposed bedrock below. [Stewart Falls](https://waterfallrecord.com/2019/07/25/stewart-falls-utah/) shows the contrast of a jet clearing a cliff and breaking into a low cloud at the foot. Neither is the surveyed render location.

A coarse interpolation of the 351 profile at triple June discharge estimates 4.57 m/s normal impact at the upper shelf, compared with 11.92 m/s at the lower pool. The first receives water obliquely. Rotate splash ejection into the local receiving plane, stretch droplets along their projected velocity and attenuate them as they fall back through the plane. Keep the exposed boulder impulse and compute clearance after that displacement.

For 486 vs 480, pose 0, count B > 140 with max RGB minus min RGB < 20 in x [511,760). In rows [250,310) the shelf band goes from 48.3% to 54.8%, against 68.6% to 68.4% below in rows [370,430). This is a proxy for the bright contact, not a physical foam concentration. The pool control (487 vs 481, other site, standard June flow) in x [501,744), y [450,490) goes from 90.8% to 91.2%. Mixed light 483 still has abrupt speckles on the upper fall.

496, 497 and 499 add a second contributor to mist radius and optical weight. Use q times local flow share times squared normal speed, proportional to power per unit width, as a proxy for atomization. The response from 2 to 24 in m^4/s^3 is a visual fit. The existing tall-fall plume sets a floor, so a tall pool can already be saturated. In the same crop immediately above the contact (rows [190,250)) coverage changes from 74.9% to 85.0%, shelf 54.8% to 54.0%, below 68.4% to 67.2%, pool 91.2% to 91.2%. The fan is clearest from the sides in poses 1 and 2. This is an appearance model with 48 mist parcels and 128 splash parcels. It does not track droplet mass.

### Side-lit jet diagnosis

At pose 4 in 499, measure rows [62,180) within 18 pixels of x = 410 - 0.355 y at native 768x432. Of 4,248 pixels in that strip, 407 have B - R > 30 and mean RGB < 105. 500 disables STW_RIVER_BLOCKS and has 405, 501 disables near terrain shadows and has 407. The six eight-connected clusters of at least eight pixels survive both. In the earlier raw 478 lighting capture the median light.sun_vis on those dark pixels is zero versus one elsewhere in the strip. The two depth distributions overlap. Suspect projection of the opaque scene's light field. Need to retain the larger shaded region below and avoid bleeding sky into the jet.

In the 478 raw light buffer test, mixing the centre twice with four samples displaced by 6 pixels changed mean visibility in the dark patches from 0.032 to 0.445. The lower shadow core changed from 0.004 to 0.006. This was an offline estimate. Live 502 used a 1.2% frame-height radius capped at 12 pixels and a 0.08 to 1.40 m clearance fade. 148 blue pixels remained. Live 509 weighted the five taps equally, radius 1.4% capped at 16 pixels, clearance 0.04 to 0.65 m. 46 pixels remained and the two largest groups were 20 and 13 pixels. Mean lower jet in y [230,300) within 18 px of x = 401 - 0.12 y changed from 57.62 to 57.96. Reject sky and opaque foreground samples. This is still a screen-space estimate. Nearby occluders outside the view cannot be reconstructed.

Motion 511 used the 509 shader with the path held still at 50 fps (step 2) for 351 frames. The first side view visibly changed terrain shadows around frame 77. The wide flood also loaded a shadow on the right. Local review clips 01 and 04 omit the first 115 frames, 02 and 03 are complete. No time scaling. 504/511-04 is an evaluation-only width x2, depth x3^0.6 and speed x3^0.4 network with sixfold discharge. The right part of the receiver cuts into the falling sheet in the wide stress test. Check terrain depth before interpreting this as a discontinuity in foam.

### Contact on a wide face

At the flood test (504/511-04) the persistent contour is near these (x,y) pixels at 1280x720, from left to right: (540,500), (600,504), (640,499), (680,486), (720,458), (760,440), (800,364). At 512 reconstruct the rock with the inverse view projection from the depth dump. Resolve in the local cross-channel, downstream and downward basis of 13169. Compare each point to the central ballistic trajectory (6.17 m drop at 4.64 m throw) extended across the channel. Estimate the line-of-sight clearance by intersecting the camera ray with this nominal parabola. At x = 600 the rock is about 1.75 m farther than the nominal trajectory. At x = 760 this gap is about 0.21 m. These are estimates before lateral velocity and rib variation. Look for a bank intersection on the right and the common end of the jet on the left. The image is for visual stress only. Flooding a normally narrow channel does not provide a calibrated flood profile.

513/514 soften sheet coverage when the distance to the opaque surface falls below an effective thickness. The thickness adds aerated spread over flight time to the intact core depth and stops growing at 42 cm. Use the fixed polyline above as a centreline, linearly interpolated in x. For each x find the largest downward drop in mean RGB across four rows within 14 px of the line. On the right (x in [665,805)) the 90th percentile fell from 63.1 to 45.3. On the left ([540,665)) it stayed essentially unchanged, 55.1 to 54.9. Off-stream control at x < 180 changed by an average absolute 0.037 levels. In 515 model an extra 45 ms of arrival spread scaled by breakup and packet density. Single-frame right and left results are 45.7 and 55.3. Pool and side-on results need a motion check since moving strands can dominate the single-frame response.

Compare 511-04 with 517-05 before trimming or re-encoding, frames 115 to 350 inclusive. Average each pixel across time before computing the same per-column maximum four-pixel drop. Median on left falls from 15.41 to 12.63 and on right from 12.57 to 10.98. The 90th percentiles go from 21.05 to 19.90 and 34.06 to 32.18. Mean levels in these strips also dropped (156.61 to 151.32 and 185.30 to 177.87). The line is still visible. The next test should check whether droplets can hit the sidewall earlier than the centre.

### Additional Utah reference review

Reviewed eight more photographs or still frames on 2026-12-13, kept outside the repo. Do not use them as textures or as camera-matched ground truth.

* In the [Upper Provo side view](https://www.roadtripryan.com/go/resources/content/utah/northern-utah/upper-provo-river-falls/user-submitted/ryancornia-1568731153902.jpg) a dark stepped opening splits the bright flow. Whitewater rolls over the bottom with an asymmetric fan. Dark reflecting water returns beside the fan while a few long white streaks continue downriver. The [front view](https://www.americansouthwest.net/utah/uinta-mountains/provo-river-falls_l.html) shows a bright broad apron interrupted by cast shadows. The [moving camera preview](https://www.storyblocks.com/video/stock/panning-view-of-upper-provo-river-falls-352314081) was evaluated as a single frame only.
* The [Bridal Veil view](https://www.world-of-waterfalls.com/userwaterfallreviews/bridal-veil-falls-4/) and [autumn view](https://www.hughbarrowblog.com/blog/2023/72/index.php) show a tall fall widening into distinct tongues, thin gaps exposing the cliff and then a field of divided whitewater around boulders. Compare this with a low, broad Provo-style ledge separately. Smoothness in stills depends on shutter time.
* In 511-04 the clearest discrepancies are the even curtain crest, a straight base across the left side, and the absence of a fan on the rising right side. Measure the last one first. Preserve dark openings and bank rock. These are comparisons across sites. No claim that the in-engine test sites are either named waterfall.

### Earlier splash at the high bank

[Toquerville Falls in a sediment-rich flow](https://myattgreen.blogspot.com/2017/04/toquerville-falls.html) has a broad white edge immediately where the streams hit, but a large area of brown water farther away. In the [lower discharge view](https://www.gentrilee.com/www.gentrileeblog.com/toquerville-falls-utah) separate areas of spray align with individual channels. The [view looking down on the pool](https://www.theoutbound.com/utah/photography/explore-toquerville-falls) likewise has strong concentration at the impact. Treat these as spatial comparisons. The streams and illumination differ across sites.

Project 13169's nominal trajectories back into 512. At lane fractions 0.2, 0.4, 0.6, 0.8 and 1 on the right, the first sampled occlusion was at 0.95, 0.925, 0.90, 0.85 and 0.775 of the flight, respectively. The left lanes remained visible to the end. This only describes the visible terrain from that camera. For simulation use terrain samples in world space, independent of the view.

For 521 to 529 test bright near-neutral spray in a strip on the high bank. Pose 2, 1280x720, x in [725,850), abs(y - 450 + 0.68 (x - 725)) < 42. Threshold mean RGB > 165 with max minus min channel < 25. Compare the same x-range at 495 < y < 580 below, and the dry region x in [935,1100), 320 < y < 460. The footprint follows the visible high bank. This metric checks whether the intended area changes, not whether the whole fall matches a particular photo.

The four wing samples use the existing terrain contract, at lateral fractions -1, -0.5, 0.5 and 1. Test the last quarter of flight for a crossing, then bisect six times. Avoid retiming a lane already buried at the start of this window. Only the spray and mist move. They interpolate between bank arrival times and the original centreline time, with a local cross slope estimated from differences in adjacent arrival times. This is a static approximation that does not follow every pulse or move the sheet geometry. The instance grows by 16 bytes to 192.

In 517 vs 533 over frames 115 to 350 the active strip rose from 47.48% to 49.34% bright neutral coverage, with downstream 50.22% to 50.18%. The median persistent edge on the right decreased 10.98 to 10.72 but the 90th percentile rose 32.18 to 32.70. Only the bank splash improvement is supported. Strong seams persist.

### Upstream diagonal, wide jet 13169

A diagonal stripe crosses the feed to the brink in 527 pose 2. At 1280 by 720 measure x in [457,566), y within 16 rows of round(171 + 0.33 (x - 457)). The metric is the 90th percentile of absolute mean RGB differences four rows apart. 527 scores 94.7. Switching the sun to 17:00 UTC gives 68.0 but leaves the streak. The STW_RIVERS_DEBUG=2 view is a diagnostic of the aeration field. It also shows the wedge. 537 (debug 4) reveals a long, narrow water mesh in precisely this position. Without the local displaced water mesh (536), the line vanishes and contrast drops to 69.3. Testing the nearer surface instead of interpolating depth between the two surfaces (538) does not help, 95.3. The visible waterfall is still rendered in all these runs. The pool mesh supplies important motion elsewhere.

A grade fade between 0.18 and 0.45 (541) left a narrow blue edge despite reducing the score to 68.7. The replacement compares the channel drop over a half-width with the mean depth. Start fading at one depth and finish at two. This is a support heuristic for the local mesh, independent of the camera. The affected segments in this flood case measure 2.03 and 3.22 depths. Run 544 scores 69.3 and the pool control retains 89.6% bright coverage vs 89.7% before. Morning scores 70.3, up from 68.0, so also check against the morning mesh-off control. A contrast score alone cannot distinguish the artificial edge from moving whitewater.

In 540, 436 frames climbing above the lip, the largest change in mean gray between adjacent frames at 320 by 180 was 0.41 on an 8-bit scale. This checks global flashes only. From above the sheet, the blue and white patches are much too distinct. Compare the broken but continuous froth just upstream of the ledges in the Upper Provo photos above.

Morning 550 with the free surface disabled scores 70.3 as well. Mean absolute difference from 546 in the stripe is 0.1 gray levels. This rules out the local mesh as the source of the remaining contrast there.

### Fast water above the drop

[Upper Provo, lateral view](https://www.roadtripryan.com/go/resources/content/utah/northern-utah/upper-provo-river-falls/user-submitted/ryancornia-1568731239323.jpg) shows the bed through the smooth approach, then a broken white tongue on the steeper flow. [Front view](https://www.americansouthwest.net/utah/photographs700/provo-river-falls.jpg) shows a bright, connected curtain with small variations down the main fall and abrupt shadows from the canopy. These are qualitative comparisons, with unmatched exposure, camera and flow.

At pose 2 measure x in [402,548), abs(y - 156 - 0.54 (x - 427)) < 23. This wider strip includes bank and water. Measure mean channel intensity, fraction above 210 and p90 absolute change four rows above each pixel, all from the engine PPM. The related diagonal test used a different strip. Verify pool stability separately by comparing absolute channel differences for x in [300,960) below row 517 in both control poses.

551 blends toward expected foam cover. Afternoon p90 drops from 65.7 to 48.3, but the brightest pixels shrink from 17.8% to 6.0%. 554 instead scatters light through suspended air with a weight based on depth times speed times grade, proportional to stream power per unit width. This retains 18.0% bright pixels and lowers p90 only to 57.7. The long blotches remain. These weights are heuristic.

557 blends the expected albedo contribution too. It still blurs the surface. For 564 the 18 cm wave is a perturbation bounded by min(p,1-p), preserving the expected fraction p for symmetric noise. The second moment for shading is carried separately. 567 reduces the maximum blend to 47%. The coefficient multiplying the bubble layer drops to 0.68. From the original survey, speed times depth times positive grade exceeds the lower ramp value (0.055) along 0% of channel length in grade [0,.01), 0.16% in [.01,.05), 1.75% in [.05,.18), 12.45% in [.18,.45), 52.22% in [.45,3). This is a visual proxy, not a measured air concentration.

To track a crest during the 1280 by 720 climb, linearly interpolate centers at frames 115,200,300,400,500,550. Centers in quarter pixels of the image dimensions are (130,55), (130,53), (131,51), (137,47), (141,44), (149,46). Multiply by four and truncate. Sample the surrounding 58 by 44 pixels from the original capture. Average over 436 frames. Grayscale below 95 falls from 30.2% (540) to 0.1% (560), above 210 from 23.9% to 10.9%. Average p90 four-row change falls from 76.8 to 31.7. Too little bed remains in the overhead view.

### Storm runoff and grounded breaks

[NPS Summer rainfall, Zion Canyon](https://npgallery.nps.gov/AssetDetail/4e87e5ab-61f0-4c8c-955f-80ae6c4d5b96), 853 by 480 stream. At 60 s a narrow free jet veers outward on contact with the first ledge. From 68.8 to 70.5 s the low broad drop has dark stationary gaps and a prominent central rock that splits the curtain. White tips and the splash keep changing within that pattern. At 79 s the turbid brown river overtops a rock and pours into a small white trough. This is a storm reference, distinct from the clear approach at Upper Provo. No source media are loaded by the engine.

### Selective mixing

570/573 ties the air layer and the 18 cm eddy contribution to local boil. The 436 frame crest crop gives 9.2% dark, 18.0% bright, mean 163.7 and p90 edge 56.5 averaged across frames. Mean absolute frame difference in the moving crop is 6.60 vs 7.48 in 540 and 3.84 in 560. This includes camera motion. In the wider static strip, afternoon p90 65.7 to 57.0, bright 17.8% to 15.7%. Morning p90 99.0 to 99.3, bright 19.7% to 18.9%. The two control pool regions changed by 0.09 and 0.67 intensity units. Remaining faults include a strong bright crest nearly across the channel and very long straight streaks on the airborne sheet.

### Flow around a raised sill

The [USBR Water Measurement Manual, section 2, equation 2-38](https://www.usbr.gov/tsc/techreferences/mands/wmm/WMM_3rd_2001.pdf#page=21) gives theoretical discharge per width proportional to available head raised to 3/2 under critical conditions. That assumption approximates a free overfall. It cannot capture pressure, curvature, lateral velocities or a drowned outlet. Compare against the previous depth-to-the-5/3 strip weights at the same incoming discharge. The lane abscissae are eight midpoint samples. At the wide cliff (13169) crest heights relative to the lowest lane in metres are 0, 0.65, 1.11, 1.43, 1.62, 1.52, 1.09, 0.55. The second tier (14447) rises almost monotonically across the channel. The desired response is different in these two cases.

Simple lane correction (582): lower the reference to the minimum of the two central symmetric pair means. Remove the prior limit of one depth for raised rock. When the two middle lanes rise by 0.6 m at depth 0.2 m, the old rule assigned 16.1% of total discharge to them. This correction routes the flow around them. In the actual 13169 view the effect was barely visible.

Critical flow (586): divide sill heights by the uniform critical head from the supplied unit discharge. Retain the existing section shape. Clamp downward terrain errors to one critical head so a deeply incised edge cannot attract all the water. Use 14 bisections of the common head, then normalize. In a double precision replay of the logged profiles the largest fraction carried by a single lane was 34.9% across 145 normal-flow drops and 37.3% across 180 in the doubled-width flood. These are computed weights at load, not a measurement of pixels or a flow gauge. At the wide 13169 profile the center pair went from 18.7% to 8.2%. In contrast the two-tier 14446 profile routed flow toward just one side.

For a front view check 580/582/586 pose 0. In x [460,780), average grayscale down 50 rows starting at y 190, 265, 340 and 415. Measure the longest contiguous run of column means below 154. Runs are 17/10/11/12 px (control), 17/12/12/12 px (simple), 39/45/26/65 px (critical). This is a visibility check on separation. Larger widths do not automatically imply higher realism.

For the static camera (593) divide [460,780) by [190,465) into eight equal vertical strips. On the settled 286 frames strip six (x 660 to 699) is darkest in 272 frames, with std 2.72 in its frame mean. The darker break holds between the brighter groups. Across all strips the largest change in one mean between successive frames is 5.05 grayscale levels.

The moving residual in 593 remains too elongated. At 2.3 s over 1.7 seconds, reduce x [460,780), y [190,465) to 64 by 55 with area filtering. Subtract the temporal mean image and divide the standard deviation of horizontal differences by that of vertical differences. Result 2.16 vs 0.93 to 1.25 in four unscaled 64 by 55 Zion regions at y 323, x 289,349,548,594 starting at 68.8 s. Treat this as a cue, given the different heights and lenses. Prioritize the cliff supporting the water before returning to this.

### The cliff under the jet

Dry controls 600/601 remove both the river and the associated channel blocks. Compare 600 pose 0 with the upper walls at [Adams Canyon](https://www.roadtripryan.com/go/resources/content/utah/wasatch/adams-canyon/user-submitted/ryancornia-1536613781959.jpg). Large cracks cut across many small broken faces. Around the central landing, darker wet rock extends farther than the water. At [Upper Provo](https://upload.wikimedia.org/wikipedia/commons/b/b3/Upper_Provo_River_Utah.jpg), shelves connect across the bank before the river drops into the pool. Adding separate large polygons (602) made the scene worse. Shrinking them (606) still read as piles of individual fragments. In 614 the extra faces sample shared 3D fractures, with finer relief filtered in screen space.

At 1280 by 720 in the fixed front view use x [40,339), y [155,595) on the left and x [954,1220), y [116,616) on the right. A green pixel here means G > 1.02 R and G > 1.19 B. Contrast is the standard deviation of the grayscale difference between Gaussian blurs at sigma 2 and 13 pixels. Check intrusion of dark rock into the water at x [500,764), y [158,453), threshold 73. These are diagnostics, not goals to maximize. The left bank needs pockets of vegetation. Check the lower drop and sheltered pool as well.

Compare 614 with 618 (grass off) and 619 (micro and rock off). In x [924,1074), y [25,204), 7268 pixels in 614 and 7708 pixels in 619 differ from 618 by over 32 levels, averaged over absolute RGB differences. Root-grid suitability plus canopy masking in 624 reduces this to 16. This comparison uses the same geometry. 628 changes the rocks too, so a difference against 618 now includes geometry changes. A 35 m normal sample cannot resolve this wall. Use the finer height-window normal already returned with the sampled height. Local detail still ends at the window fade.

628 omits the smallest exposed wall pieces at level 25, while retaining loose clasts. The count at the wide cliff is 15090 instead of 24212. In 637 the bank crossing spans 486 frames after loading. At 320 by 180 the largest change in whole-frame mean grayscale was 0.456 levels. There are still light gaps between dark fragments on the left bank. Compare 629 pose 2 against the next iteration. The lower pool wall is a geometry stress test, not a reference for natural vertical rock.

## Rock contact, 638 to 655

The pale ground that showed between darker pieces in 629 broke the bank into visually disconnected bits. In 639 the terrain and outcrops use the same metre coordinates for fracture shading, with exposure fading out from 18 to 32 m around the local study. In 643 a shallow dip and a 1.72 m repeat organize the protrusions. This is a procedural hypothesis, not surveyed bedding. It cast excessively deep shadows. In 647 the extra projection tapers toward vertical faces.

In pose 2 at 1280 by 720, take mean RGB in x 95 to 357, y 205 to 395. For 629, 639, 643 and 647 the 90th percentile fell from 184.33 to 160.33, 157.67 and 159.00. Standard deviation of the difference between Gaussian blurs at sigma 1 and 4.5 px was 13.63, 11.60, 14.38 and 13.58. The last pass reduces bright gaps while retaining most of the original fine contrast. The right bank median in the front view is still 35 against 51 before. The straight underside on the ledge of 648 remains conspicuous.

651 and 652, L40S exclusive 1080p pool, before and after. Total GPU p99 9.2107 to 9.1094 ms, blocks 0.0714 to 0.0705, block shadows 0.0635 to 0.0625, resolve 0.2704 to 0.2712. No busy samples at maximum clock. Quick bench reported clock_never_warm and clock_not_ok with CPU loaded. All three determinism paths repeated. No speed or reference gate claim.

Lake Blanche controls 632 to 654 and 633 to 655 changed by mean absolute RGB 1.00 and 4.06 in the lower 40%. The second shoreline darkened by 2.2 levels. The local exposed bed mask can affect steep lake banks even though the ledge geometry only runs at rivers.

## Exposed ledge detail

For the wet shelf under the second cascade, compare the first pose of 648 at 1280 by 720. Use grayscale in x [760,1160), y [305,565), Gaussian blur 7 by 7 sigma 1.7, Canny 120 and 240, probabilistic Hough at 1 pixel and half a degree, threshold 20, minimum length 20 and maximum gap 5. Keep positive slopes between 0.14 and 0.65. This finds the high contrast straight edge under the specular patch. It is sensitive to highlights, so inspect geometry as well.

In 658, radial chipping of shared edge points preserved the mesh but left the long line intact. In 662, projecting signed distance to the channel across the rock surface made the wet film recede from the dry edge as in the [Adams Canyon photo](https://www.roadtripryan.com/go/resources/content/utah/wasatch/adams-canyon/user-submitted/ryancornia-1536613781959.jpg). In 666, moving the same points along the surface normal produced sharp triangles in grazing light. Reject that variant. The damp fringe uses the surveyed channel footprint. It does not yet track the instantaneous center of a falling jet.

Changing the perimeter before splitting (673) shortened the longest detected line to 29.2 px from 68.7 in 648. With the new perimeter alone (677) the longest was 63.2 px. The 671 right median is 38 compared with 25 in 660. Shared split points keep neighbours closed. At 673 there are still dark wedges in the upper impact zone. A geometric check is needed to separate interpenetrating rocks from the moving sheet.

669 to 670, L40S 1080p pool, before and after, exclusive. Total p99 9.1712 to 9.1255 ms. Blocks 0.0754 to 0.0750, shadow 0.0634 to 0.0677, resolve 0.2992 to 0.2746. Both had zero of 50 busy samples at maximum clock. The small shadow regression is worth watching. These measurements do not certify the target. The pond pose does not cover the worst case of a frame filled by a large close rock.
All three quick determinism paths repeated. The quick run exited 2 with clock_never_warm and clock_not_ok and a cpu_loaded warning.

## Intermediate impact, 680 to 685

The dark triangles appear where the upper jet hits the shelf. For frame zero at 1280 by 720, read the original PPM, crop x [466,684), y [130,249), and select pixels with blue minus red above 9 and green below 72 on an 8-bit scale. Count the largest eight-connected component. This measures the visible dark patch and cannot identify which rendering pass caused it. JPEG previews are for inspection only.

| View | Selected pixels | Largest component (px) |
| --- | ---: | ---: |
| [673, retained geometry](../../gallery/2026-12-13/falls-673-shot-00000.jpg) | 732 | 272 |
| [680, river rocks disabled](../../gallery/2026-12-13/falls-680-shot-00000.jpg) | 0 | 0 |
| [681, river draw disabled](../../gallery/2026-12-13/falls-681-shot-00000.jpg) | 73 | 69 |
| [684, lateral erosion](../../gallery/2026-12-13/falls-684-shot-00000.jpg) | 704 | 687 |

Trial eee8d509 pulled protruding vertices back by 72% of their intrusion along the estimated bank gradient. The total dark area decreased slightly, but the largest patch more than doubled. Reverted. The target is at most 190 px with the surrounding bank preserved. The controls implicate the interaction between the two draws. Disabling rocks also removes their flow obstacles, so these images alone cannot distinguish depth clipping, wet shading and obstacle response. Isolate those paths individually if work resumes. No new timing claim.
