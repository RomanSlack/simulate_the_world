# Flow over stones and drops

2026-12-12, water-rivers-0012. Prototype in the live renderer. All positions,
gravity and simulated seconds belong to the world. The artist-free geometric
input is the baked June channel survey. Water level, discharge and available
fall energy are estimates, and upstream catchments do not react to rain yet.

## References and choices

- [Big Cottonwood Creek, July 2008, Shaan Hurley, CC BY 2.0](https://www.flickr.com/photos/7881775@N06/2670138042)
  shows dark gaps between warm submerged cobbles, distinct aerated crests by
  boulders and large transparent pools. Its geotag is close to camera 2.
  The July photo has different flow, lighting and viewpoint. More comparisons
  and licence metadata are in [the evaluation manifest](../../bench/references/creek-manifest.json).
- [Bells Canyon photos](https://www.onxmaps.com/hiking/7062mx2wnq8e/bells-canyon-trail)
  show white ropes merging over dark wet shelves. This is a regional analogue.
  The 7.45 m drop on the western Blanche outlet is inferred from two points
  5.03 m apart in the v2 lidar chain. Those points cannot locate the exact lip.
- [Chanson on stepped flow](https://staff.civil.uq.edu.au/h.chanson/reprints/acset_94.pdf)
  motivates a ballistic trajectory with an impact below the brink.
  [Carrillo et al. on free-falling jets](https://www.mdpi.com/2073-4441/13/11/1593)
  report that entrainment and breakup develop as the jet falls. Their
  measurements concern rectangular laboratory jets. The fall shader uses
  increasing dispersion with flight time and decreasing core thickness,
  with uncalibrated transfer functions for natural irregular jets.
- [Dufficy, Eaton and Moore](https://pmc.ncbi.nlm.nih.gov/articles/PMC11598200/)
  distinguish partly and fully aerated water. The [earlier creek study](creek-surface-optics.md)
  records the initial calibration against their reach fractions. Applying a
  0.5 m roller everywhere turned 0.12 m deep streams nearly white. The new
  proxy caps the step at 0.93 times mean depth, weights the local surveyed
  gradient and damps low-speed glides. The earlier calibration numbers do
  not describe this variant. Refit the transfer against matched video.
- [Legleiter et al. on river reflectance and depth](https://remotesensing.montana.edu/documents/legleiter_et_al_2009.pdf)
  motivate separate bed and water-column terms. Suspended material is
  proxied by width and bed class using the three optical scenarios in the
  creek study. A wide reach can be clear, so direct local sampling remains
  preferable. The bed detail represents submerged cobbles only. The app's
  explicit blocks supply emergent rock geometry and waterline contact.

## Model and limits

Transport integrates segment length divided by section speed at upload.
The shader hashes travel time minus world time. Dividing this coordinate by
0.5, 0.125 or 0.0625 seconds produces integer octave periods in 2048 seconds.
Hash both endpoints modulo those periods. The two-phase local turbulence
maps use a smooth variance-normalized crossfade and their seeds wrap in the
same period. Joint blending uses the shorter wrapped time difference.
Hydraulic queries retain the original closest relative centreline. Where
the survey traces a tributary inside a larger reach, the optical owner
maximizes distance inside the bank. This removes the narrow longitudinal
cut through a larger river in flow-13-3 and flow-14-1. Velocity mixing at
a confluence remains approximate.

A 1024 by 1024 RGBA8 map records dimensionless upstream pressure, contact
occlusion, downstream wake and signed lateral deflection at startup.
Pressure increases the local waterline by up to 62% of velocity head,
bounded by 40% of mean depth. The approximation uses circular effective
obstacles of 0.71 times long radius. It ignores orientation. It is valid
inside the supplied clast working set. Regenerate it with set_obstacles
when the working set changes.

For unit discharge q, estimate critical speed as (g q)^(1/3) and divide by
0.71 for the brink. Retain 32% of the previous segment's potential energy
up to 3 m head. Given horizontal speed U, slope S, length L and gravity g,
the horizontal throw is X = min(L, 2 U^2 S/g). At T = X/U, the trajectory
meets the impact plane at height loss H = S X. Its initial downward velocity
is H/T - g T/2, which is nonnegative by construction. The sheet is a
12 by 16 grid in the river pass, culled beyond 180 m and faded after 95 m.
128 soft packets per nearby drop re-enter with launch speeds scaled to the
impact velocity normal to the plane. These packets approximate spray.
They do not track individual drops, wind drift or pool recirculation.
Reversed depth clips the extra geometry against the live scene. Sun
visibility is sampled at the background pixel and can disagree with a
detached sheet. Water does not write motion vectors.

## Reproduction

Use the v2 bake and v4n terrain. Build stw-app and stw-water-rivers with
the release profile on the pod. Run the following inside tools/remote with
the normal job limits. Replace the output name on each recording.

```bash
export STW_RIVER_BLOCKS=40.603845,-111.699916
export STW_GROUND_GRAIN=1 STW_STONE_MATERIAL=3 STW_TREE_SUN=1
export STW_SLOPE_SKY=1 STW_MINERAL_BRDF=1 STW_WARM_START=1
export STW_PROTECT_HIGHLIGHTS=1 STW_TAA=0.10,0.4,1.75,24.0
export STW_RECORD_CRF=17
tools/gpu-lock --shared "$CARGO_TARGET_DIR/release/stw" \
  --path layers/water-rivers/tools/blanche-drop.path.toml \
  --headless --no-hud --size 1280x720 --utc 2012-06-25T20:00 \
  --forest --trees --grass --shrubs --materials analytic --micro --rock \
  --near-shadows --sky-vis --taa on --rivers --aod .05 --response dorf \
  --wb d65 --look balanced --no-vignetting --target-px 2.25 --clock-rate 1 \
  --once --step 2 --record-fps 50 --record out/fall-01.mp4
```

| Camera file in tools | Block origin lat, lon | June proxy |
|---|---|---|
| blanche-drop.path.toml or blanche-fall.path.toml | 40.603845,-111.699916 | 2.3 m wide, 0.21 m deep, 1.02 m/s approach |
| bcc-rapid.path.toml | 40.622750,-111.75493 | 8.7 m wide, 0.53 m deep, 1.41 m/s |
| tributary.path.toml | 40.617371,-111.682259 | 1.7 m wide, 0.16 m deep, 0.69 m/s |

## Measurements

The fixed cameras look upstream. Use the same flags as above, replacing
the path by identical keys at t=0 and t=3, 1920x1080, --step 1,
--per-pass --stats instead of recording, and an exclusive tools/gpu-lock.
The head point for the block set stays at the rapid for all three views.

| ID | Lat, lon | Ellipsoidal height | Heading, pitch, vertical FOV |
|---|---|---:|---|
| 1 rapid | 40.62282086, -111.75508297 | 1635.07 | 64.07, -30.90, 50 |
| 5 drop | 40.60387751, -111.70008661 | 2630.83 | 107.94, -24.58, 50 |
| 12 glide | 40.67210986, -111.90832516 | 1282.55 | 174.03, -10.68, 50 |

L40S, 1080p, no clouds, per-pass timestamps. Water.rivers GPU p99 in
milliseconds after dropping 50 startup markers. The GPU sum excludes CPU
and display time. The reference 4070 SUPER is untested.

| Trial | Samples | Rapid | Drop | Glide |
|---|---:|---:|---:|---:|
| 02 v2 baseline without explicit blocks | 448 | 0.2880 | 0.2936 | 0.1496 |
| 04 curl and 16 m masks | 248 | 0.2050 | 0.1083 | 0.1192 |
| 15 jets, cobbles, clast response | 248 | 0.2155 | 0.1214 | 0.1284 |
| 18 branch 320eb307, 8 m masks and bank changes | 248 | 0.2220 | 0.1116 | 0.1145 |
| 18 all GPU passes combined | 248 | 9.4247 | 9.8390 | 5.9050 |

Trial 18 includes the narrow-stream optical changes. The final cobble size
and mixing tweaks postdate timing. nvidia-smi at 100 ms, P0 samples at
least 75% busy, median clocks 2355/2340/2400 MHz of 2520. 27/29/17
samples above 90% clock out of 27/30/18. The drop and glide had a lower
clock sample. These are provisional comparisons. The rapid misses the
0.15 ms slice even allowing 0.05 ms for geometry. The older 16 MB memory
estimate also misses. The v2 base buffers alone are about 16 MiB, with
4.14 MiB more for masks and 4 MiB when explicit obstacles are enabled.

The release suite passed 10 tests. All 24,408 coverage probe aggregates
matched baseline byte for byte. The inherited max discrepancy is 0.001304
at 0.5 m, above 0.001 on 0.22% of that group. Bench quick on 2026-12-13
at 06:33:07 UTC recognized the exclusive parent lock. All three pose and
repeat checks passed. The clock check rejected the run despite 98.2 to
98.8% busy. This is not a benchmark pass.

## Visual review

Gallery/live flow-20-rapid, flow-21-tributary and flow-24-drop are the
clearest three live passes. Extracted frames reviewed at 360, 390, 430,
768, 1024 and 1280 pixels wide. Flow-19-wide has two foreground tree
occlusions. The small creek still stretches a few foam streaks down rock
faces. Several lowland banks are too straight and the broad slow reach
lacks local canopy reflections. Short steep drops can end in an abrupt
line. Camera 14-4, positioned from a surveyed tributary, landed 8.83 m
below rendered terrain. It is retained as a failed alignment probe.

## Fixed-view motion

For motion use five seconds per camera, no explicit blocks, --step 2 and
--record-fps 50, matched at 1920x1080. The half-second and two-second
phase transitions occur inside each clip. The long 2048 second wrap has
a packing unit test only. Run tools/flow_motion.py with --camera 1, 5 or
12 on the corresponding flow-02 and flow-26 recordings. It discards the
first 31 frames. D2 is the mean absolute difference between a luma frame
and the average of its two neighbours, on the camera crop, in 8-bit units.
Peak ratio divides the largest per-frame D2 by the median. Both intentional
water motion and temporal aliasing increase D2.

| View | D2 old to new | Peak ratio old to new | Median moving track dy, px/frame | New fraction downward |
|---|---|---|---|---|
| Rapid | 2.147 to 7.145 | 1.289 to 1.107 | 2.73 to 3.72 | 99.0% of 70,268 |
| Drop | 0.647 to 3.351 | 3.133 to 1.226 | 2.41 to 15.41 | 98.3% of 8,468 |
| Glide | 0.599 to 0.591 | 1.712 to 1.268 | Not tracked | Not tracked |

Tracked points passed a one-pixel forward/backward check and moved at
least 0.65 pixels. The drop moves faster and the peak ratios are lower.
Absolute acceleration grew on both whitewater views. These numbers do
not establish freedom from shimmer or agreement with measured discharge.
