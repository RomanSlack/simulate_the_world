# Light audit: one unit of sunlight from the sun to the pixel

Lane `audit-light`, 2026-12-24. Base `44c1282e` (swarm/2026-12-25), plus the pushed branches of light, gi, camera and night as of 21:50. File names are relative to `engine/`.

"Read" means checked by reading the code only. "Ran" means a test or a calculation was run; section 4 lists them.

## 1. The chain

| Step | Factor | Where | Verdict |
|---|---|---|---|
| 1 | Sun irradiance above the air, TSIS-1 spectrum to Rec.709, by distance | `celestial/src/lib.rs` `sun_irradiance_toa` | right (read) |
| 2 | Transmittance to the ground, integrated over each band, refracted path | `atmosphere/src/model.rs` `band_transmittance` | right (read). Water and clouds use the monochromatic GPU table instead (finding 8) |
| 3 | Below 0.5 deg: lifted sun times one fade for the frame | `apps/stw/src/engine.rs` `ground_irradiance` | approximation; night replaces it by height (ADR 0108) |
| 4 | Height of the pixel | `app.slang` `sun_height_k` | missing on some surfaces (section 2) |
| 5 | Sun and sky to "shade units": S = a fade tint, K = a tint E_sky / E_ref | `engine.rs` `Lighting::new` | right (read) |
| 6 | Shade in 8-bit sRGB: albedo (S n.l + K (0.6 + 0.4 n.up)) | `terrain.slang` `fs_color` | right (read). A specular lobe has to carry pi here, and does |
| 7 | Albedo back out: colour / terrain's shade | `app.slang` resolve | **bug, fixed** (finding 1) |
| 8 | Sun visibility: min(contact, cascades, horizon) x cloud | `sun_vis.slang` | right (read): cloud once, terrain once |
| 9 | Sky: SH9 with cosine lobe, cloudy over clear ratio, light scattered below the eye, night floor | `engine.rs`, `sh9.rs` | right (read) |
| 10 | Sky visibility over the flat-horizon value, plus one bounce from the hidden part | `app.slang` `sky_term_factor` | right (read); missing on trees, blades and water |
| 11 | Back to radiance: E_ref / (pi a tint) x pre_exposure | `engine.rs` `scale` | right (read): pi exactly once |
| 12 | Aerial perspective, then TAA | `sky.slang`, `taau.slang` | TAA: **bug, fixed** (finding 2) |
| 13 | Exposure and white balance | `exposure.rs`, `optics.slang` | right (read), except the unused compensation sign (finding 10) |
| 14 | Lens, noise, tone curve, sRGB, dither, 8 bits, in this order | `optics.slang` `finish` | order right (read). Eye had no dither: **bug, fixed** (finding 3) |

## 2. By surface

yes: applied once. no: missing. "own": the surface pass has its own version.

| Factor | terrain | rock | stone | grass canopy | grass blade | shrub | tree | conifer stand | snow | lake | river |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1/pi | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| Cosine | yes | yes | yes | yes | own | own | own | own | yes | yes | yes |
| Terrain and cloud shadow on the sun | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes | yes |
| Sun by height | yes | yes | yes | yes | no | no | no | no | yes | yes | yes |
| Sun colour integrated over the band | yes | yes | yes | yes | yes | yes | yes | yes | yes | no | no |
| Sky cut by terrain | yes | yes | yes | yes | no | yes | no | yes | yes | reflection only | reflection only |
| Direction of the twilight sky | yes | yes | yes | yes | no | no | no | no | yes | yes | yes |
| Shade keeps the sky's colour | yes | yes | yes | yes | no (night) | yes | no (night) | yes | yes | yes | yes |
| Bounce off in terrain shadow | yes | yes | yes | yes | none | yes | was no, fixed | yes | yes | none | none |

"no (night)": wrong in the base, already corrected on `swarm/night`.

**Moonlight** takes the same path: the Moon's irradiance replaces the Sun's in step 1, and the SH9 sky is rebuilt from it. So the table holds for moonlight too. Differences: twilight sky stays as a second light until the sun is well down, moonlight starts in one step when the Moon crosses 0 deg, and the shadow body was wrong in the base from about -0.8 to -6 deg (finding 9).

## 3. Findings

Ranked by expected effect on the picture. None was measured in a render of the whole scene.

1. **Fixed. Slopes facing away from the sun lost part of their light.** `app.slang`, the three divisors of the relight. The resolve divided by max(shade, a quarter of flat ground's shade), although terrain's colour was made with the smaller, true shade. The floor was there for the depth-derivative normal, which is garbage on silhouettes; since ADR 0028 the resolve has terrain's own normal. Trigger: any slope with n.l = 0 on a sunny day. Light left over, calculated:

   | Sun on level ground / sky | 40 deg slope, sun at 30 deg | 60 deg slope | 80 deg slope |
   |---|---|---|---|
   | 3 | 0.91 | 0.80 | 0.67 |
   | 5 | 0.60 | 0.53 | 0.45 |
   | 7 | 0.45 | 0.40 | 0.33 |

   Where the rock unmix is active the same floor cancels, so vegetated slopes and snow suffered most. Now the floor applies only where terrain left no normal.
2. **Fixed. TAA mixed two exposures.** `taau.slang`: the history holds radiance x last frame's `pre_exposure` and was blended with this frame's without rescaling. Trigger: any frame while the exposure adapts.
3. **Fixed. The eye's picture was not dithered.** `optics.slang` `finish`, eye branch: smooth dark skies were rounded straight to 8 bits. The camera has noise and the look path already had dither.
4. **Fixed. Trees in a mountain's shadow kept light from sunlit ground.** `sun_vis.slang`: `light.sky_vis.y` held only the cloud. Ambient on the tree was too bright by 1.34x (sun 2 times the sky) to 1.86x (5 times), from the resolve's own weights.
5. **Fixed on `swarm/night`, not here. Shaded blades and trees kept the sun's warmth.** The resolve scaled all channels by the sun's share of the luminance. With a share of 0.7 the shade had blue over red 1.16 where the sky alone gives 2.0. `swarm/grass` has a second version of the same fix (`sun_share`); keep one. Night's `relight` covers trees as well.
6. **Open. The conifer stand and the shrubs use the same floor** (`stand.slang` line 472, `shrubs.slang` line 454), with the depth-derivative normal, so they still read the ground's albedo too dark on slopes facing away. They need `terrain.normal` bound first.
7. **Open. Trees, blades, river foam and lake water take the full sky** in gorges and under cliffs; `light.sky_vis` is already there for them.
8. **Open. Water's sun has another colour than the land's at low sun.** `atmosphere_frame.slang` `sun_radiance` uses three single wavelengths; land uses the band integral. atmosphere-0016 found the three-wavelength sun 13 to 30% too yellow against libRadtran at a grazing sun.
9. **Fixed on `swarm/night`. Shadows from the Moon while the Sun still lights the frame**, sun between about -0.8 and -6 deg (`key_body` against `moon_key`).
10. **Fixed on `swarm/night`. `ExposureProgram::compensation_ev` had the wrong sign.** I found no use of it in the base.
11. **Open, small.** Vegetation lacks `sun_height_k`, so at low sun it is dimmer than the rock next to it. Rain dims the land's sun but not the lake's. Reflections in the wet film ignore `sky_vis`. Tree and block shadows have a fixed 2 x 2 filter, so no penumbra growth. Shading uses the geometric sun, shadows the refracted one, up to about 0.5 deg apart at the horizon.

### Branches

- **light** has withdrawn its sunset by height in favour of night's (1a5fd5aa), so there is only one again.
- **gi**, ADR 0115: `lighting.local` multiplies ambient that can already hold occlusion: `root_sky` under trunks, the stem term on snow, `tuft_vis_sky` in grass, and the near-terrain sky march from 0.25 to 6 m. Compare one still with each of them off. `ambient_share` does not know the stand, shrubs or snow.
- **camera** and **night** both change the observer setup in `engine.rs`.

### Checked and found right (read)

pi in `mineral_sun`, leaf and bark highlights, foam and cobbles; SH9 basis and band factors; `V0 = (1 + n.up) / 2` for a flat horizon; AgX matrices and their order; ISO meter constant to 18% grey; Moon glare normalisation; clouds rescale their own history.

## 4. What was run

RTX PRO 4500 pod, release build, 2026-12-24. No timings were taken.

| Test | Old code | New code |
|---|---|---|
| `apps/stw/tests/terrain_shade.rs`: albedo 0.3 on slopes from -85 to 85 deg, sun at 45 deg | fails, 0.094 at -85 deg | passes, within 0.001 |
| `render-core` `taau_history_follows_the_exposure`: noisy still image, exposure doubles in one frame | output 1.08 times the first frame (1.11 with a narrow clip box) | 2.00 times |
| `camera-optics` `eye_display_is_dithered`: five night levels within one code (llvmpipe, CPU) | mean 36.000 five times | 35.85, 35.92, 36.01, 36.08, 36.15 |

- The doubling is a worst case. A normal adaptation step is a few percent per frame, and the lag is then a few frames.
- `cargo test --lib` of stw-app, lighting-gi and camera-optics: 58, 25 and 16 passed. All 6 GPU tests of camera-optics passed.
- `lunar_veil_tracks_visible_flux` compared bytes of different frames, which the dither changes. It now renders one frame index.
- Clippy: no warnings from these changes. The 6 in stw-app are older and fixed on `swarm/audit-core`.
- **Finding 4 has no automatic test.** The shader compiles and the app builds with it; the size of the error is calculated.
- The other numbers in section 3 are calculations from the formulas in the code. Everything marked "read" was not run.
