# Mount Olympus, from the valley to the summit

First application of [focused hill climbing](../FOCUSED-HILL-CLIMBING.md), 2026-12-12. Build on [vv014](olympus-vv014.md) and [geology-0014](../../tasks/geology/0014-rock-reads-at-range.md). The owner knows the Wasatch in many kinds of light. The foothills already look convincing to them. The exposed mountain still looks smooth when sunlight should reveal a complicated arrangement of planes and shadows.

## Four stops on one continuous flight

Each stop is a place to move around freely. These are framing instructions. Solve and save the actual camera poses against the terrain and references before scoring.

| Stop | Camera | What to judge |
|---|---|---|
| 1. Valley | Standing in central South Salt Lake looking toward Olympus in summer. Use a natural field of view. | Recognizable skyline, large ribs, pale exposed faces, dark draws and the foothills we want to preserve. Keep the existing Millcreek view as a separate regression check. |
| 2. Approach | Stand 0.75 to 1 mile (1.2 to 1.6 km) out from the foot of the mountain, looking up. Measure from the slope break, not the summit. | The face should loom overhead. Follow cliff bands, shadow edges, chutes, vegetation in cracks and transitions into scree. |
| 3. Above the ridge | Start about 500 m from the summit and approach to 250 m at or slightly above summit elevation. Look down obliquely with enough width for the crest and slope below. | Trace the same ribs into the ridge. Check depth, broken ledges, parallax, cast shadows and, where visible, the foothills. |
| 4. On the summit | Stand at eye height. Look down a chute, then turn west along the falling ridge toward the opposite range. | Foreground fractures, blocks, chips, ground contact and small shadows must agree with the face just crossed. Keep the valley and distant range visible in the westward test. |

Fly the route both ways, pause, turn and move sideways near each handoff. Track the same ledge and its shadow through changes in detail. Check a cold approach as well as settled frames for holes, popping, shimmer, sliding texture and late shadows. Repeat with the same seed and compare at identical times.

Start with clean summer air, natural vegetation and no built world. Retain molecular scattering and plausible natural aerosols. Use the [Valley View](valley-view.md) clean-air baseline for exploration. Match photo-day conditions separately using [the stored poses](../../bench/mountains/views.json). Hold the camera fixed while changing high sun to grazing sun and then passing cloud shadow. A painted dark patch will fail that test.

## Reference inventory, first pass

| Evidence | Use and limits |
|---|---|
| Local vv001, West Jordan, July 2015 | Distant Olympus and Raymond at a narrow field of view. Mask structures and isolate Olympus. Still need the South Salt Lake sightline. |
| Local [vv014, Jeff McGrath, June 2008](https://commons.wikimedia.org/wiki/File:June_2008_-_Mount_Olympus_Utah.jpg) | West face in low sun, ribs and shaded couloir. Use its solved pose. Verify distances before treating any photo as stop 2. |
| [August 2017 ascent, Stav is Lost](https://stavislost.com/hikes/trail/mt-olympus/) | Candidates 4, 5 and 11 for the approach, 14 to 16 for summit rock, 17 and 18 for east and west summit views. They follow the trail, so the perspective differs from the valley approach. |
| [West Slab to summit ridge](https://www.summitpost.org/summit-ridge-of-mount-olympus-seen-from-the-top-of-the-west-slab-route-wasatch-range-ut/978821) and [summit descent view](https://girlonahike.com/hiking-mt-olympus.html) | Candidate ridge and valley context. Still need an actual elevated oblique at 250 to 500 m and close views down the chosen chute. |
| Local [vv009](valley-mountains-vv009.md) | Transfer check for granite on Twin Peaks. Olympus is outside the frame. |

Local photos and attribution live under `$STW_DATA/refs/valley-view/photos/` with `manifest.jsonl`. External links are leads only. Check rights, date, location, lens, sun, north versus south summit and identifiable terrain before adding to the scored set. Record uncertainty. Use only natural regions for comparison.

## First experiment to run after filling reference gaps

The [geology log](../../layers/geology/experiments.jsonl) gives 2 to 8 pixel rock texture relative to the photo of 0.54 for vv001 and 1.11 for vv014 after the terrain split change. These are whole rock masks. A uniform increase in roughness could make the closer match worse. Also, that split recovered measured terrain previously lost to coarse fallback. Test what reaches the screen first.

1. Pick one identifiable rib and adjacent chute. Compare the source lidar, v4 height pages, selected mesh, normals, sun visibility and final image at matched footprints. Use [mountain diagnostics](../../bench/mountains/render.sh) where available. Check actual coverage and spacing at each stop. A height field cannot describe an undercut.
2. Compare ridge error in pixels, 4 to 16 pixel relief, rock texture and cast-shadow overlap at two sun angles. If the ridge exists in the data and disappears during selection or lighting, fix that loss first. If detail is absent below reliable sampling, test the generator.
3. Test a planet-fixed field of bedding and intersecting fractures conditioned on mapped geology, local structure and exposure. Derive visible steps, blocks, normals and shadowing from the same features. Preserve measured coarse shape and mean reflectance. Filter unresolved features into shading as distance grows. Normals alone cannot change a silhouette or cast a ledge shadow. [ADR 0027](../decisions/0027-rock-relief-displacement-hook.md) is proposed. Check its status before changing the terrain contract.
4. Show photo, baseline and candidate crops plus a live moving pass. Check foothills, independent granite, repeatability and cost. Report CPU/GPU p99 and memory at 1080p. Keep the [Valley View](../decisions/0019-valley-view-profile.md) 41.7 ms profile and the default Dive 10 ms gate separate. Verify on the RTX 4070 SUPER before claiming either.

Open question for the first comparison: does the missing relief come from measured shape being lost, from shadowing, or from structure finer than the measurements?

## Baseline 2026-12-12

[Replay](../../bench/paths/olympus.path.toml) at 100 path frames/s. The provisional summit is a measured local maximum at 40.656840, -111.770836, ellipsoidal height 2734.63 m. The valley and approach are 12.01 and 4.60 km from it. Approximate slope break at longitude -111.808 on the approach gives 1.44 km to the foothills. The ridge stops are 496 and 252 m horizontally from the summit. The south and west summit frames share the same eye 1.735 m above the engine terrain. These are inspection views, not solved photo poses.

Use the [Runpod setup](../RUNPOD.md) and the v4n override for this replay. From the remote worktree after the release build:

```sh
export STW_TERRAIN_PAGES=/workspace/stw/derived/terrain/v4n
nice -n 19 tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" \
  --headless --no-hud --path olympus --utc 2012-06-25T23:30 --aod 0.05 \
  --response dorf --wb scene --no-vignetting --taa on --materials analytic \
  --trees --grass --rock --forest --shrubs --size 1920x1080 --warm 400 \
  --shots 100,2300,4200,4700,6000,6500 --shots-dir out/olympus/summer
```

- All six settled frames had zero ancestor and capped clusters. This leaves the actual detail selected and the appearance of the rock open to scrutiny.
- Nine ascent photos inspected under `$STW_DATA/refs/olympus`. Frame 18 has angular rubble beside the westward drop. The engine has green ground and smooth slabs. The crest location and lens differ, so use it qualitatively.
- Diagnostic frames 4700, 6000 and 6500 with `--rock-debug` show green where coarse rock fraction is high and local exposed rock is low. The summit's v21q L18 cell (face 4, i 7501, j 67814) stores 180/255 rock. Near the south-facing eye almost all of the bottom quarter reads as non-rock. Screen coverage and cell area measure different things.
- With `--no-rock-material` the large dark lines on the 252 m face disappear. The green summit persists. Keep the current default. The control removes too much rock structure.
- Next test: compare local rock placement on exposed convex crests versus protected benches at matched slope. Test whether the current slope ranking suppresses rubble on the crest. Preserve measured cell means and check another ridge and the foothills before changing placement. Treat the long dark material bands as a separate experiment.

## West face inspection, 12 December 2026

[AX129_095E, Axiom Images](https://www.axiomimages.com/aerial-stock-footage/locations/mount-olympus/AX129_095E) is an evaluation-only aerial preview. Keep the watermarked preview outside git. No footage in the runtime. The summer replay differs in snow, light, forest, sky and exposure. Use the split comparison for shape.

Run `--path olympus-west`. A two-second lead precedes the 22 s flight. Compare frames 200, 700, 1100, 1500, 2000 and 2400 to source seconds 0, 5, 9, 13, 18 and 22. Approximate pose from the north and south summit pixels and early distant peaks, constant vertical FOV and a constant-acceleration flight. Rounded model errors reach 3 px per summit axis at 854 x 480. This measures the fit to hand-picked landmarks only. Foreground parallax remains approximate.

For the texture diagnostic resize to 854 x 480, take log(8 + Rec.709 luma in byte units), subtract Gaussian blurs at sigma s and 2s for s = 0.65, 1.3, 2.6, 5.2, 10.4, 20.8 px. Compute standard deviations in [215,455) x [128,302). Average the absolute natural log of render/reference standard deviation ratios across all 36 samples. Lower is closer in contrast. Trees or noise can improve this number without improving rock geometry. Inspect the moving comparison as well.

### Reproducing the rock inspection

The gallery's 09 flights use the live app. On the pod with terrain pages configured, run the following inside the synced checkout. The rock coverage switch uses the measured cell fraction in place of the binary subcell placement. Albedo grain, relief, fracture shading and cast shadows remain enabled. Forest is hidden to check the bare surface. These settings are for inspection only.

```sh
export STW_ROCK_FLAT=1 STW_COARSE_TALUS=1
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" \
  --path olympus-west --utc 2012-06-26T00:55 --aod 0.05 \
  --headless --no-hud --size 1280x720 --response dorf --wb d65 --no-vignetting \
  --no-forest --rock --near-shadows --sky-vis --materials analytic --micro \
  --target-px 1.5 --taa on --once --step 4 --record-fps 25 --record /tmp/west.mp4
```

Use `olympus-ribs` and add `--exif 8,0.00556,100` for the synthetic close pass. Use `olympus` and change UTC to `2012-06-25T22:00` for the four-view loop. The clock advances 4 path frames per encoded frame. Playback rate does not measure engine speed.

For pose checks replace the recording options from `--once` onwards with `--warm 170 --shots 200,700,1100,1500,2000,2400 --shots-dir /tmp/west`. Convert the PPMs to same-name JPEGs at ffmpeg quality 2. The chute check instead uses frame 1900 of the ribs path with 130 warm frames. Save the six reference frames as ref-0.png through ref-22.png using the times above.

```sh
python apps/stw/tools/olympus_check.py west /tmp/west "$STW_DATA/refs/olympus/oblique"
python apps/stw/tools/olympus_check.py chute /tmp/ribs/shot-01900.jpg
```

The chute check compares luma three pixels either side of the old line x = 464 + 0.23 y over rows 42 through 284, after a 1.4 px Gaussian blur. This is a regression check for that shot only.
