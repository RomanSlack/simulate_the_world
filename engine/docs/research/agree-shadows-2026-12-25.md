# Who sees the sun: every system that darkens a pixel (agree-shadows, 2026-12-25)

Read from the code of `origin/swarm/2026-12-25` at 40c8a450 (**merged**) and of the waiting branches gi (b873cc37), one-light (f09d77c1), plant-shadows (d65281b1) and light (2377c28c). No render yet: everything here is read or computed, and says which. Files are under `engine/`.

## 1. The systems

| # | System | Where | Reaches | Ends or fades | Holds |
|---|---|---|---|---|---|
| H | Horizon pages and near terrain march | `lighting-gi/shaders/sun_vis.slang` `horizon_eval` | everywhere | exact disc fraction, no cut-off | terrain only |
| C | Cloud shadow map | same, `cloud_map` | everywhere | none | clouds; multiplied in |
| K | Contact ray in `vis.depth` | same, `contact_ray` | 40 px, at most 2 m (2 m from about 47 m on); gi: 240 px, at most 3 m (from about 12 m on) | range only | whatever is in the depth buffer, plants included |
| T | Tree sun map, 25 cm, 512 m wide | `app.slang` `direct_visibility` | 215 to 255 m ACROSS the sun; on the ground ALONG it that is divided by sin(sun): 304 to 361 m at 45 deg, 629 to 749 m at 20 deg | map edge .84 to .998 | broadleaves; conifer instances (thinned 300 to 420 m, `HANDOVER_M`); oak and sage to 45 to 60 m |
| R | Broadleaf rings | `far_shadow_read.slang` | from T's edge to 2.6 to 2.75 km | same coordinate as T: a true hand-over | broadleaves only |
| B | Boulders' own sun map | `talus_pass.rs` `sun_projection` | 20 m each side at eye level, to 600 m from the air | map edge | talus blocks only |
| S | Mapped conifers traced | `stand.slang` `spire_trace`, `dark` | from 180 to 250 m of CAMERA distance, 130 m along the ray | footprint 3.5 to 6 m | mapped conifers |
| P | Canopy statistics and explicit crowns | `stand.slang`, `shrubs.slang`, grass `canopy_main` | where they draw | crown radius over footprint | their own crowns only |
| F | Foot shade and crown path | `tuft_vis_sun`, `leaves.slang`, `shoots.slang`, `near.slang` | per plant | crown path hands over to T at 205 to 250 m | the plant itself |

`light.sun_vis` = min(K, H) x C (the cascades are off in the app). The resolve's `sunlight` = `sun_vis` x B x T x R.

## 2. Which receiver reads what, merged branch

y: read. -: missing. own: only its own crowns.

| Receiver | H, C, K | T | R | B | S | Notes |
|---|---|---|---|---|---|---|
| Bare ground, rock, alpine | y | y | y | y | y, as a factor on ALL light (fault 1) | |
| Grass blades, canopy, flowers | y (K averaged over 8 pixels) | y | y | y | y, same fault, not on blades | blades also carry F: foot counted by K and F (gi repairs it) |
| Ground snow | y | y | y | y | y, same fault | glints read `sun_vis` only: they sparkle in tree shade |
| Boulders | y | y | y | y | - | returned before the stand is composited |
| Broadleaf and near conifer crowns | y | y | - | y | - | returned before R: nothing past T |
| Shrubs, `shrubs.surface` | y | - | - | - | y, same fault | |
| Far conifers (alpha -4) | y | - | - | - | y (own trace) | no broadleaf shadow |
| Stand statistics (alpha > 0) | y | - | - | - | own | |
| Lakes, rivers, falls, wetland water | y | - | - | - | - | the bed below has T, R, B; the water's own colour, foam and glint do not |

## 3. What the waiting branches change

| Branch | Change to visibility | Leaves open |
|---|---|---|
| gi | K longer (3 m, 240 px), a normal that is safe at silhouettes; F of blades fades out where K resolves them (footprint 2 to 12 mm) | R, S unchanged |
| one-light | Sun by height for every receiver; `sky_vis.y` now cloud x H | T, R, B still missing on water, stand |
| plant-shadows | T gets a 2.7 cm map to 45 m and the disc's real penumbra; oak casts to 110 to 160 m, sage to 60 to 90 m; R reaches crowns; shrubs take T and R | S (fault 1); fault 2 is new there |
| light | measurements and comments only | all |

## 4. Faults

Computed with a small CPU twin of the lines named. Sun 173 W/m2 at normal incidence and sky 28.6 at 64 deg are `light`'s measurement; other heights use exp(-0.13 airmass), an assumption.

**1. A conifer's shadow is taken off ALL the light, on top of T (worst, all branches).** `stand.slang` publishes one number, `dark`, and `app.slang` does `outc *= 1 - dark`. `dark` assumes the pixel still has its full sun. T and S overlap from 180 m to T's edge, and there T has already removed the sun, so the sky's light is cut too. Shaded over lit open ground, sky open 0.6:

| Sun | Direction from the eye | 100 m | 215 m | 250 m | 280 m | 300 m | 420 m on |
|---|---|---|---|---|---|---|---|
| 20 deg | along the sun | 0.306 | 0.181 | **0.056** | **0.056** | **0.056** | 0.184 |
| 45 deg | along the sun | 0.180 | 0.100 | **0.019** | **0.019** | **0.019** | 0.108 |
| 45 deg | across the sun | 0.180 | 0.100 | 0.104 | 0.108 | 0.108 | 0.108 |
| 65 deg | along the sun | 0.155 | 0.084 | 0.030 | 0.092 | 0.093 | 0.093 |

So a band of shadows 3 to 6 times too dark, toward and away from the sun only. The same happens wherever R, B, K or a cloud already shades the ground (K and clouds only partly, since `ds` knows `sun_vis`). It is also a luminance factor, so shade past 250 m keeps the colour of sunlight, while shade before 180 m has the sky's.

**2. plant-shadows at d65281b1 (gone in 67ac00b0, which takes the whole correction out, so shrubs again get no shade from taller plants): an oak's own shadow counts as a taller plant's.** `over_shrubs` takes blockers more than 1.5 to 5 m UP THE RAY. At a low sun that is not taller: 1.7 m of oak is 5 m up a 20 degree ray. `shrubs.surface` already holds that shade, and the correction scales the whole radiance. Ground already shaded by a 4 m oak gets another factor 0.77 at 65 deg, 0.65 at 45, 0.50 at 20, 0.59 at 10. The threshold should be a height: multiply d by sin(sun).

**3. Sunset: far conifers all turn fully lit below 1.15 degrees.** `sunlit = vis > 0.01 && le.z > 0.02`, else `lit = 1`. The explicit crowns do the opposite at the same place (`cl > 0.02 ? 1 : 0`). The sun keeps full strength until 0.5 deg (`SUN_FADE_DEG`) and H to the last of the disc. The ground's tree shadows vanish at the same moment.

**4. Water never sees plant or boulder shade.** Merged and every branch. In a tree's shade at 45 deg the water's own light (foam, silt, glint) is 1/0.18 = 5.5 times that of the shaded bank.

**5. Crowns counted twice in T's corners.** `leaves.slang` and `shoots.slang` drop their own crown path by the round distance from the sun axis (205 to 250 m), T ends by the square one (215 to 255 m). In 27 % of T's area both apply.

**6. Mixed woods.** Far conifers and the stand take no shade from broadleaves (R holds them, nobody reads it); broadleaves past T take none from anything (plant-shadows adds R); broadleaves never take S.

## 5. Low sun thresholds

| System | Stops at | What it does below |
|---|---|---|
| Frame sun | -2 to 0.5 deg geometric | fades |
| H | last of the disc | exact |
| T, R, B | none | keep their shade |
| Far conifers S | 1.15 deg | **fully lit** |
| Explicit crowns P | 1.15 deg over the SLOPE | fully dark |
| Shrub crowns | 2.3 deg over the slope | fully dark |
| Shrub patch shadow | 1.15 deg over the slope | lit |
| Grass tuft shadows | longest at 20.5 deg | shadow length held |

## 6. For anyone adding a system (light-b2, plant-shadows-b2, raytrace)

- Multiply the DIRECT light only, before shading. Never scale a finished colour.
- T and S are both on from 180 m to 255 m / sin(sun). A new system must replace both there, not add a third.
- Hand over in one coordinate. T, R and B use light space, S and all plant ranges use camera distance: they agree only across the sun.
- A ray-traced term already contains F, K and T for the plants it traces. Turn those off per receiver, or crowns darken two to three times.
- Receivers to feed: `sunlight` in the resolve, `shrubs.surface`, `trees_conifer.stand`, the water passes, snow glints. The last four read `light.sun_vis` alone.

## 7. State at the end of the night: nothing here was compiled, tested or rendered

Faults 1 and 3 have code on `swarm/agree-shadows`, off by default (`STW_STAND_SHADE`, 0 old, 1 new, 2 new with the trees' sky share also within 180 m). No build slot came free on pods 6 and 8 between 00:07 and 01:13. By reading, 0 gives the merged picture.

- The table was read from the code; line by line checks against a debug view are missing.
- The numbers in section 4 come from a script that copies the formulas by hand. Only the test `conifer_shade_keeps_the_sky_across_the_handover` was meant to hold them, and it has not run. It checks a copy of the formulas plus two source lines, not the shader itself.
- Not computed: the mean shaded share at 45 degrees of sun by distance for grass, shrubs and the stand's statistics. The brief asked for it.
- Left out of the fix: ground seen through stand statistics (alpha above 0) still gets the old factor. The step from no tree sky share below 180 m to the full one at 250 m stays in mode 1: 0.18 to 0.108 at 45 degrees.
- Faults 4, 5 and 6 have no code.

To prove or reject it: `cargo test -p stw-trees-conifer-stand --test model`, build stw-app, then `bench/agree_shadows.sh OUT "0 1 2"` (four poses, never tried, they may need moving).
