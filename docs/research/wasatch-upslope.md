# Formation along the Wasatch Front

The [IPEX IOP3 radar observations](https://ams.confex.com/ams/10Meso/webprogram/Paper62222.html) distinguish shallow flow along the barrier from cross-barrier flow at mid and upper mountain levels. The latter produced ascent around 2 m/s near the windward slopes in that event. The [synoptic analysis](https://journals.ametsoc.org/view/journals/mwre/134/2/mwr3051.1.xml) reports 5 to 10 m/s cross-barrier winds aloft. These are case measurements, not a typical summer sounding. Valley wind alone is a poor proxy for ridge uplift.

[Salt Lake Valley VTMX observations](https://home.chpc.utah.edu/~u0035056/old_content/field_campaigns/vtmx/doe.pdf) also describe daytime upslope and lake-breeze flow. Separate daytime heating, valley convergence, large-scale forcing and lake moisture in future evaluations. Keep terrain fixed as air flows through the condensation zone. [NWS layer-cloud guidance](https://www.weather.gov/media/zhu/ZHU_Training_Page/clouds/forecast_layer_clouds/Layer_Cloud_Forecasting.pdf) connects cloud onset with the height where ascending moist air saturates.

## Controlled case

The synthetic wasatch-upslope snapshot tests mechanical ascent only. A 20-minute humidity ramp narrows the inflow temperature minus dew point from 26 to 8 K and back. The [approximate lifting condensation level](https://journals.ametsoc.org/view/journals/atsc/74/12/jas-d-17-0102.1.xml) of 125 m/K above a 1300 m parcel origin moves from 4550 to 2300 m. This is a prescribed perturbation, not observed weather. The approximation is less reliable at the dry end.

The terrain input is the pipeline's Copernicus GLO-30 N40 W112 DEM. Average groups of five samples, then filter to about 470 m sigma to remove individual cliffs. The experiment neglects the geoid offset. Estimate ascent by differencing terrain over 480 seconds of incoming flow, bounded to 2.5 m/s in either direction. The scenario uses 8 m/s eastward and 2 m/s northward. Cloud thickness and extinction are diagnostic. Parcel depth, response time, edge width and turbulence amplitudes need validation. This GPU study bypasses ERA5 calibration and CPU density parity for this synthetic snapshot. It does not replace the calibrated global field or ADR 0041's ordered work.

## Reproduce the comparison

Run the following on the machine holding the input tile. Transfer only the generated 720 by 720 float grid via STW_PUSH_DATA=derived/clouds/upslope.

```sh
python3 layers/clouds/tools/upslope/terrain.py "$STW_DATA"/raw/copernicus_glo30/*N40_00_W112_00_DEM.tif "$STW_DATA"/derived/clouds/upslope/n40w112.f32
```

On the pod use the live app with these settings under the shared GPU lock. Select front.path.toml or crest.path.toml. Use unique output paths per run.

```sh
export STW_CLOUDS_SETTINGS=thick=1,clip=0,sun=7,vbase=0.38,diffk=0.18,far=108
export STW_SHADOW=slices=8
tools/gpu-lock --shared "$CARGO_TARGET_DIR"/release/stw --headless --no-hud --snow --materials analytic --micro --rock --near-shadows --sky-vis --taa on --utc 2012-06-25T21:00 --aod .05 --wb scene --response dorf --no-vignetting --target-px 2.25 --look balanced --clock-rate 60 --path layers/clouds/tools/upslope/front.path.toml --size 1600x900 --step 4 --record-fps 25 --record "$OUTPUT" --once --clouds --clouds-profile valley-view --clouds-snapshot wasatch-upslope
```

In the second trial the first three existing coverage octaves advect a bounded dew-point anomaly. At peak humidity the depression ranges from 7 to 17 K. The 8-slice terrain shadow map follows the same density field as the camera. There is still lag during accelerated playback. The optical model treats this layer as liquid. No condensate budget, precipitation feedback, blocking solver or leeward wave train is included.

## Accelerated shadow replay

The eight-slice setting above reproduces the earlier cadence only on the parent of 65de4d29. On the later build the simulated time step selects the fast path automatically. At 60x, one 25 fps frame spans 2.4 simulated seconds. The 256 by 256 march updates all rows at that instant. The following frame publishes the result. Compare grove-37 with 40 and 38 with 41 using `layers/clouds/tools/upslope/shadow_steps.py`. The lower-frame update ratios fell from 3.350 to 0.801 and 1.535 to 0.901. See the [journal](../../journal/2026-12-13.md) for timing caveats.
