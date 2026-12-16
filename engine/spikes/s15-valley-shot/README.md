# Spike S15: standing in the valley

Task: [`tasks/spikes/s15-valley-shot.md`](../../tasks/spikes/s15-valley-shot.md). The owner asked for "a cool shot of how, if you were standing in the valley, the world is looking so far". This spike composes everything that exists today into one honest picture, and lists what had to be faked or left out. It is a showcase, not a bench: the frame budget does not apply.

## The shot

- **Where:** the Salt Lake Valley floor west of Broads Fork Twin Peaks, 40.6005 N, 111.8215 W (WGS84 / ITRF2014, like the terrain pages), ground 1,413.4 m ellipsoidal (about 1,429 m above sea level), eye 1.7 m above the ground. The foreground and the whole range in view are inside the 1 m lidar pages (data level 23). Twin Peaks (3,453 m) is the central summit, 8.79 km away at bearing 94.9 deg, 13.2 deg above the horizon. Chosen by `s15 probe` (every candidate spot from 40.590 to 40.620 N, 111.826 to 111.795 W, its data level and distance).
- **Camera:** looking at Twin Peaks (yaw 94.91 deg), pitch +5 deg, vertical field of view 40 deg (66 deg horizontal), 1920 x 1080, 4 samples per pixel.
- **When:**

| Shot | UTC | Local | Sun az / el | ERA5 snapshot (advection) | Why |
|---|---|---|---|---|---|
| hero | 2012-06-25 01:30 | 24 June 19:30 MDT | 288.2 / 15.0 deg | era5-2012-06-25T01 (+30 min) | evening light from behind the observer onto the front; `cloudtest`: spot in sun (0.93), 56% of the view box in sun |
| morning | 2012-06-25 13:30 | 25 June 07:30 MDT | 71.8 / 14.9 deg | era5-2012-06-25T13 (+30 min) | low sun just above the crest, inside the frame on the left |
| era5 | 2012-06-25 18:00 | 25 June 12:00 MDT | 125.5 / 64.4 deg | era5-2012-06-25T18 (0) | the Natural Present default weather instant (clouds-0004) |

The day is the clouds layer's default weather day; the times were chosen with `s15 cloudtest` (fraction of a 10 x 20 km box of the view in direct sun after cloud shadows, per candidate time, below). At 23:30 UTC, the first choice, a 9 km ice cloud (sigma_t about 4e-3 per m) shaded the whole valley floor, so the hero moved to 01:30.

| Candidate (UTC, snapshot) | view box in sun | spot in sun |
|---|---|---|
| 00:30 T00 | 0.48 | 0.95 |
| 01:00 T01 | 0.58 | 0.44 |
| **01:30 T01** | **0.56** | **0.93** |
| 02:00 T02 | 0.19 | 0.08 |
| 21:30 T21 | 0.77 | 1.00 |
| 22:00 T22 / 22:30 T22 | 0.36 / 0.48 | 0.15 / 0.06 |
| 23:00 T23 | 0.36 | 0.50 |
| 13:00 T13 / **13:30 T13** | 0.01 / 0.23 | 0.01 / 0.00 |
| **18:00 T18** | 0.52 | 1.00 |

- **Seeds:** every jitter and Monte Carlo direction from an integer hash of (pixel x, y, sample, purpose) and `S15_SEED = 0x53150001`; terrain world seed `0x5354575f4e503031` (layer id 9); clouds world seed `NP_WORLD_SEED = 0x4e50313939312030`; camera noise seed `0x53150001`. Rendering is deterministic up to rayon's floating-point summation order inside a pixel (none: each pixel is summed by one thread).

## How it is composed

Everything runs through the published CPU function (or CPU reference path) of the layer that owns it, in f64, on the pod's CPUs; only the observer runs on the GPU. Per camera sample:

1. **Primary visibility:** ray march of the terrain height field (`stw-terrain`: `page_for` + `eval`, the same pages, Catmull-Rom and zero-mean octaves as `height_at`; vertex level chosen so one cell is at most one pixel footprint), step 0.6 x height above ground, bisection refine. The shading normal is `height_at`'s analytic normal.
2. **Sun:** `stw-celestial` `SkyState` (DE440 fit) for the direction and angular radius, TSIS-1 top-of-atmosphere irradiance per Rec.709 channel; one point of the disc per sample (soft shadows); limb-darkened disc radiance where the sun is in frame.
3. **Terrain shadows:** a ray toward that point of the sun disc against the same height field, to 150 km. This is the brute-force reference that `lighting-gi`'s horizon pages approximate (those are on the unmerged branch `lighting-gi/0002-horizon-pages`).
4. **Sky light on surfaces:** 6 cosine-weighted rays per sample against the terrain (lighting-gi Decision 2's horizon integral, by Monte Carlo); open rays read a 256 x 128 camera-local sky map (clear sky plus clouds), blocked rays see sunlit, unshadowed terrain (one bounce).
5. **Atmosphere:** `stw-atmosphere` `natural_present_slc` (OPAC continental clean, AOD 0.082), CPU LUTs (transmittance 512 x 128, multiple scattering 64 x 32 x 2). Sky pixels: `model::sky_radiance`. Aerial perspective: the same Hillaire LUT march (`sky_radiance_parts`' loop, delta-M) cut at the surface distance, 40 steps; the layer's froxel volume (atmosphere-0005) does not exist yet. World points map into the atmosphere's sphere through the camera's local frame (bottom = 1,300 m).
6. **Clouds:** `stw-clouds` `cloud_density` on the ERA5 snapshot of the hour, calibrated over a 9 x 9 deg block (as `wasatch_xsection`), advected by the snapshot's wind. The lighting is S15's, written from the clouds README "Lighting" section because the layer has no march yet (clouds-0006): sun through the atmosphere's transmittance, cloud optical depth to the sun over 7 doubling segments to 6.35 km, HG + Draine liquid phase (Jendersie and d'Eon 2023, droplet diameter 17 um) and HG 0.75 for ice, Wrenninge octaves with the layer's unfitted `CloudParams::ms_octaves` (0.5, 0.5, 0.5), isotropic sky and ground ambient attenuated by two samples above and below. Clouds take aerial perspective at their transmittance-weighted distance. Cloud shadows on the ground: a 40-step march of the shell toward the sun.
7. **Surfaces (stages):** see `src/veg.rs`. Placement uses `layers/ecology/README.md`'s zone table verbatim (valley floor below 4,500 ft, benches to 5,300 ft, foothills 5,000 to 8,000 ft, montane 7,000 to 10,000 ft with conifers on north slopes and "shrub or grass on south faces", subalpine 9,000 to 10,500 ft, alpine above), overlaps split at their midpoints, heights made orthometric with the EGM2008 undulation (-16 m).
   - stage 1: the atmosphere layer's default regional ground albedo, 0.3 grey (`DEFAULT_GROUND_ALBEDO`), everywhere.
   - stage 2: + S12's far-field stand material F (subalpine fir, 1,248 stems/ha, LAI 4.3; `$STW_DATA/spikes/s12/ftab-v5.bin`, a BRF table over sun and view zenith and relative azimuth plus a white-sky factor) on subalpine ground and montane north faces.
   - stage 3: + S14's L3 stand materials at S14's own density (mountain big sagebrush, 25% cover; Gambel oak clones; `$STW_DATA/spikes/s14/material-v1.bin`, BRF over sun, view and phase angle plus sky response) on valley floor and benches (sage), foothills and montane south faces (oak).
   - stage 4: + S10's talus far-field reflectance above treeline: 0.159, 0.145, 0.132 (linear Rec.709), the shader's octave fold (`ground.wgsl` `composite`, mode 2, K_ndf, f_eff) evaluated on `calib_talus.json` and the Starley matrix colour from `sites.json` (reproduced here in Python; the fan and oak sites give 0.094/0.080/0.068 and 0.142/0.101/0.070).
8. **Observer:** `stw-camera-optics` on the GPU (710, 711) or on llvmpipe with `S15_SOFTWARE=1` (712 to 715; same WGSL): the HDR radiance is metered with the layer's histogram and `metered_luminance` (5th to 95th percentile), exposed by `ExposureProgram::handheld()` (f/4, shutter then ISO), and imaged by `CameraObserver` (vignetting, shot and read noise, response curve), `color.display` read back.

## Results

Gallery `gallery/2026-12-11/`: `710` (step 1: terrain, sky, sun, clouds, shadows, grey ground), `711` (+ S12 forest), `712` (+ S14 sage and oak), `713` (+ S10 talus: the hero), `714` (morning), `715` (ERA5 18:00).

Render time on the pod (1920 x 1080, 4 spp, CPU f64; the pod is shared, so rayon got about 15 to 20 of its 128 cores; the observer pass is milliseconds on GPU or llvmpipe and not listed):

| Element (CPU seconds, summed over threads) | hero step 1 (710) | hero (713) | morning (714) | era5 (715) |
|---|---|---|---|---|
| terrain primary visibility (ray march) | 701 | 735 | 730 | 785 |
| terrain sun visibility (shadow rays) | 189 | 203 | 190 | 87 |
| sky light occlusion (6 rays per sample) | 675 | 721 | 718 | 772 |
| clouds along the view, incl. their aerial perspective | 683 | 748 | 448 | 546 |
| aerial perspective and sky (atmosphere) | 91 | 99 | 95 | 101 |
| cloud shadows on the ground | 65 | 69 | 40 | 71 |
| surface materials (zones, tables) | 0.7 | 1 | 1 | 1 |
| **wall clock** | **162 s** | **182 s** | **150 s** | **160 s** |

Setup (CPU LUTs, cloud calibration, sky map) is about 4 s. Per-element times for every render are in the `<tag>.json` sidecar next to the image in `$STW_DATA/spikes/s15/`.

What the images show, honestly:

- The front reads correctly from the valley: the lidar ridgelines, Twin Peaks centred, the Bonneville benches at the range foot, mountain shadow in the morning, high cloud and its shadows in the evening. The sky, sun and atmosphere are the shipped layers' own numbers; nothing is tuned by eye.
- Surfaces are far-field stand materials on 1 m lidar, so up close (the bottom half of the frame) the ground is a smooth tinted plane. That is the biggest gap between this and a photograph.
- Zones end in hard contour lines (oak below, fir above, talus on the summit) because ecology has no cover fractions yet; the foothills are one uniform oak blanket.
- At 18:00 the clouds show as stacked flat slabs with vertical walls. The density is bilinear in the ERA5 grid, so these are not cell edges; the likely cause is that coverage is a 2D field extruded by the vertical profile, and the erosion detail that would break it fades at kilometre footprints. Seen side-on from the ground this looks wrong. Not diagnosed further (clouds layer, not S15).
- S15's first cloud march used a fixed step grid, which showed as horizontal bands in the 18:00 clouds; the step grid is now jittered per sample. 710 to 712 were rendered before that fix (their clouds are low-contrast and show no visible banding); 713 to 715 after it.

## Integration gaps this exposed

Each is a candidate task.

1. **No surface material layer.** Nothing published says what colour the ground is: no soils, geology or land-cover layer yet, so stage 1 is the atmosphere's 0.3 grey and later stages borrow spike tables. Candidate: a `materials` contract (albedo or BRF per address) fed by soils/geology data, with spikes S10, S12 and S14 as its first entries.
2. **Ecology is a README table, not code.** S15 re-implements the zone rules in `veg.rs` (elevation and aspect only, overlaps split at midpoints by S15's choice). Candidate: `ecology-0001`, a CPU and GPU `zone(address)` with moisture, aspect and soil, plus fractional cover so stands do not end in a hard contour line (visible in every stage-2 to stage-4 image).
3. **Spikes have no library targets.** S12's and S14's materials are only reachable as ad hoc binary tables in `$STW_DATA/spikes/` whose layouts S15 had to reverse from the spike sources; S10's calibration (`calib_talus.json`) exists only in another agent's gitignored worktree `out/`, so its far reflectance was reproduced by hand in Python. Candidate: each material spike publishes a small versioned table with a manifest and a loader crate.
4. **Wrong communities for this view.** S12 is subalpine fir (the montane north faces here are Douglas fir, white fir and aspen); S14 is mountain big sagebrush at one density (the bench is basin or Wyoming big sagebrush, cheatgrass and urban); S13 is a subalpine meadow with no stored material, so it is left out. No riparian, grass, aspen, maple or snow material exists. S12's far material is validated at 16 km only (S12 fails at 1 to 4 km, the foothills here).
5. **Near field has nothing.** The 1.7 m observer's foreground is 1 m lidar under a far-field stand BRF: no plants, rocks or ground detail. S10's near-field ground and S14's plant geometry exist only as GPU spike programs. Candidate: a near-field composition task once `ground` and `shrubs` ship.
6. **The lidar keeps humans.** The 2023 SLCo lidar bare earth still has house pads, roads and the quarry at the Big Cottonwood mouth (not checked how much of each is in frame; the long terraces at the range foot are mostly the natural Lake Bonneville benches); the Natural Present needs them un-graded. Candidate: terrain task "un-human the lidar" (fill cuts from the Copernicus or pre-development surface).
7. **No primary GPU path to compose into.** The terrain forward pass is a debug Lambert with no depth output, so S15 is a CPU f64 renderer that calls each layer's CPU function. Candidate: render-core task for a deferred G-buffer (depth, normal, material id) that layers shade into.
8. **Lighting pieces not merged or not built:** horizon pages (lighting-gi, unmerged branch), aerial-perspective froxels (atmosphere-0005), the clouds raymarch and its lighting fit (clouds-0006, clouds-0008), sky SH9 / ambient. S15 used brute-force references for each; they are what those tasks should match.
9. **Small fixes found on the way:** `layers/clouds/examples/wasatch_xsection.rs` puts Twin Peaks at 40.6609, -111.6466, about 9 km from the summit (`terrain::view::TWIN_PEAKS` is 40.593883, -111.720792); the atmosphere maps ellipsoidal height to its sphere with no geoid (16 m here); `photometry::luminance` already includes 683 lm/W, which S15 doubled once (worth a doc line).
10. **GPU contention on the pod.** The observer pass (a few ms of GPU) waited more than 10 minutes behind a queued exclusive timing run; S15 now runs it on llvmpipe (`S15_SOFTWARE=1`), as `optics-demo` does. A showcase pipeline wants a CPU reference of the observer or a small GPU reserved for non-timing work.

## Reproduce

```sh
tools/remote spikes/s15-valley-shot/run.sh hero 4          # one shot and stage (CPU render, then camera-optics under gpu-lock --shared)
tools/remote spikes/s15-valley-shot/batch.sh                # hero stages 2 to 4, morning and era5 at stage 4
tools/remote spikes/s15-valley-shot/cloudtest.sh "25 1 30 1" # cloud shadows over the view for a candidate time
```

Needs on the pod (`STW_PUSH_DATA`): `derived/terrain/v1`, `derived/clouds/snapshots/era5-2012-06-25T{01,13,18}.stwc`, `spikes/s12/ftab-v5.bin`, `spikes/s14/material-v1.bin`. Outputs land in `$STW_DATA/spikes/s15/` (`STW_PULL_DATA=spikes/s15`).
