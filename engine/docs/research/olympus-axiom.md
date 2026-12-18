# Olympus west face, private aerial evaluation

Use the first 22 seconds of [Axiom Images AX129_095E](https://www.axiomimages.com/aerial-stock-footage/locations/mount-olympus/AX129_095E). Leave the watermarked preview outside git and the runtime. Never texture the mountain with the evaluation target.

## What to look for

At 9 seconds the exposed face is quiet between long breaks. In the live capture a dark swath cuts across it. At 22 seconds a steep broken ridge sits next to a broad pale slab, separated by a narrow vegetated cut. Both surfaces ripple in the render. At ledge distance the mesh experiment looks like pieces pushed onto a wall. Its silhouette test only demonstrated that the pieces protrude.

[ChuckCG's Blender tutorial](https://www.youtube.com/watch?v=tCCNi_vx4A4) builds a connected mass and scrapes planes before fine relief. [This environment breakdown](https://80.lv/articles/crafting-a-modular-greek-scene-001agt-cgma-004adk-005cg) separates large forms, intermediate breaks and fine detail. Transfer that order of work. Keep everything procedural. The [Sugar House geologic map description, p. 19](https://ugspub.nr.utah.gov/publications/open_file_reports/ofr-687.pdf#page=23) describes variable bedding in northern Olympus quartzite. It does not establish uniform spacing or a single material across the mountain.

Test fitting local planes to measured elevations at several radii. Preserve low-residual slab interiors and carry aligned recesses along broken margins into the shadow pass. Test loose pieces in debris pockets separately. Verify that a second sun angle moves the shadows and that material detail survives in quiet areas.

## Repeatable test

Record the untrimmed live video as in docs/goals/olympus-four-views.md. Use OpenCV and NumPy.

```sh
python apps/stw/tools/axiom.py "$STW_DATA/refs/olympus/oblique/AX129_095E.mp4" /tmp/west.mp4
```

Directories with the six JPEG shots work for screening. Compare like encodings. The 89 video samples comprise six search times and 83 intermediate times. Adjacent samples are correlated. A different flight is still needed for independent validation. Lower is closer for all metrics. Report masked absolute luma error in 8-bit codes, the same error blurred at sigma 4, and the gap in mean absolute fine detail above a sigma 1.5 blur. Compare median displacement differences across grid points per quarter second, averaged over the flight. Motion includes timing quantization and moving occlusions. Broad errors can reflect exposure, pose, vegetation or relief. A blurred frame can win on pixel error. Always inspect the synchronized pair.

## December 12 pass

Use STW_OLYMPUS_BLOCKS=1, STW_RECORD_CRF=19, STW_ROCK_FLAT=1 and STW_COARSE_TALUS=1 with the west command. Hold D65 and AOD 0.05. Six-shot JPEG control MAE 28.990. Ten fits varying FOV and altitude and re-solving the peak tracks all scored worse (29.268 to 36.015). The 31 degree variant improved second 22 in isolation. Increasing AOD to 0.15 at 00:15 UTC sacrificed detail. Leave the existing path and air unchanged.

| June 26 UTC | Six keys | Other 83 | Other blurred | Other detail gap | Motion px |
| --- | ---: | ---: | ---: | ---: | ---: |
| 00:55 | 28.974 | 29.490 | 19.484 | 2.763 | 1.582 |
| 00:15 | 28.554 | 28.784 | 18.637 | 2.950 | 1.582 |

Earlier sun helps broad shadows but loses detail. The 23 CRF trial is excluded. The motion score shows no gain. No change to runtime defaults.

## Source data check

At 9 seconds in a 60 x 60 crop starting x 240 y 180 at 854 x 480, OpenCV grayscale mean is 128.7 on the preview and 101.0 for 00:15 with v5-june. V4-june gives 101.2, v2-june 90.6, v5-july 97.1. Same terrain, weather, sun and camera. The dark diagonal survives all four. The data choice affects the error but the comparison cannot separate light, cover, registration, and albedo. Treat a slope-dependent lift as a diagnostic only. The angle between the ground and the light when the satellite imaged the surface differs from today's slope and sun.

The first trial lifted the exposed quartzite component toward its geological end member with a maximum ratio of 1.65. Weight was 0.65 times one minus smoothstep(0.55, 0.88, normal dot up). It retained grain, normal relief, shadows and measured color variation. Same 9 s crop improved from 101.0 to 112.8. The broken ridge also became too bright. Compared with the 00:15 control, search errors at seconds 0 and 22 rose from 27.15 and 31.30 to 28.26 and 32.45. Intermediate MAE 28.423, blurred 16.998, detail gap 2.104, motion 1.584. See local olympus-11-lift-pair.mp4.

## Second trial

The opt-in STW_OLYMPUS_LIFT in 6789c907 tapers the lift at both extremes of slope. It operates in the no-forest, cell-mean, coarse talus profile, independently of camera position. At 00:15 the JPEG search MAE was 28.610 disabled, 28.411 at 0.65 and 29.167 at 1.0. The strongest trial raises the 9 s patch to 118.9 but regresses 0 s to 30.25 and 22 s to 34.10. Do not apply it as a global correction. The added local_detail_mae compares the mean absolute high-pass amplitude within 15 x 15 neighborhoods at the same locations. A mask test caught leakage from a wider filter into the logo margin.

With STW_OLYMPUS_LIFT=0.65 the matched CRF 19 recording scores 28.256 on keys, 28.537 between keys, 16.995 blurred, 2.049 detail gap, 3.565 local detail error and 1.579 motion. Control 10 local detail error is 3.827. Second 0 still regresses 27.08 to 28.31, second 22 from 32.24 to 32.56. The first lift trial was marginally better on raw luma and marginally worse on local detail. No evidence of a meaningful difference in motion. Neither pass resolves the geometry.
