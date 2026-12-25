# Full Moon at local midnight (lane hour-fullmoon, 2026-12-25)

Place: Mount Olympus viewpoint, 40.656 N 111.835 W. Clear air of `natural_present_slc`.
"Ran" = `cargo test --release -p stw-celestial --test moonlight -- --nocapture` (CPU models of
`celestial` and `atmosphere`, no GPU). Lux and cd/m2 are photopic.

## The two full Moons (ran)

| | 29 July 2026, 00:00 MDT (06 UTC) | 22 January 2027, 00:00 MST (07 UTC) |
|---|---|---|
| Least phase angle, geocentric | 2.06 deg at about 15:00 UTC that day | 1.65 deg at about 12:30 UTC that day |
| Moon height, azimuth | **23.8 deg**, 160 | **70.4 deg**, 160 |
| Highest that UTC day | 26.7 deg | 71.2 deg |
| Phase angle seen from here | 5.1 deg, waxing | 3.4 deg, waxing |
| Moonlight outside the air | 0.277 lx | 0.414 lx |
| Beam at the ground, facing it | 0.173 lx | 0.339 lx |
| On the level: beam + sky | 0.070 + 0.021 = **0.091 lx** | 0.319 + 0.048 = **0.367 lx** |
| Sky at the zenith | 2.8 mcd/m2 (19.0 mag/arcsec2) | 18.8 mcd/m2 (16.9; the Moon is 20 deg away) |
| Sky 3 deg up, away from the Moon | 15 mcd/m2 | 29 mcd/m2 |
| Faintest star, naked eye | 5.0 mag | 4.1 mag |
| Catalogue stars that bright, whole sphere | 1,630 (8,894 to mag 6.5) | 578 |
| Moon radius, so the full width of a shadow edge | 0.250 deg: 8.7 mm per metre | 0.283 deg: 9.9 mm per metre |

Winter gives four times the light of summer on level ground: height (2.3x), distance (1.3x),
clearer air path (1.3x) and phase (1.2x). Above that comes the snow.

## Against published measurements

| Quantity | Published | Engine before | Engine now |
|---|---|---|---|
| Full over half Moon, outside the air | 12.8 [1]; 12.8 [2] (1.5 against 90 deg) | 10.6 | 12.8 |
| Light at 1.5 / 3 / 5 / 10 / 30 / 60 / 90 deg, lx | .391 .337 .303 .254 .151 .073 .031 [2] | .305 .294 .281 .249 .154 .072 .029 | .393 .345 .308 .258 .155 .075 .031 |
| Facing the Moon, 14 Nov 2016, 55.5 deg up | 0.30 lx [3] | | 0.263 beam alone; with the sky: test queued, not run yet |
| On the level, same | 0.26 lx [3] | | |
| Typical summer full Moon, level | 0.05 to 0.10 lx [1][3] | 0.087 | 0.091 |
| Reflectance 440 over 555 nm, 1.5 / 90 deg | 0.84 / 0.74 [2] | a blackbody of B-V 0.92 | 0.83 / 0.76 |
| Moonlight blue over red (Rec.709) | follows from [2] | 0.54 | 0.64 |
| Zenith sky, clear full Moon | 4.3 to 6.9 mcd/m2, Potsdam, with town light [4] | | 2.8 (24 deg up), 9.2 (60 deg up) |
| Moonless clear ground | 0.7 to 3 mlx [1] | 2 mlx floor | same |

[1] Hanel et al. 2018, arXiv 1709.09558, Table 1. [2] LIME ATBD D5, 2025 (lime.uva.es), Table 2,
computed here with a 133.1 klx Sun. [3] Kyba, Mohar and Posch 2017, A&G 58, 1.31. [4] Puschnig
et al. 2014, arXiv 1307.2038, Table 2. Stars: Crumey 2014, arXiv 1405.4209, eq. 55 with F = 2.
Kieffer and Stone 2005 (ROLO) and Krisciunas and Schaefer 1991 could not be opened tonight and
are not used.

## What was wrong

1. **No opposition surge.** The law `0.026 a` in magnitudes misses 28% of light at 1.5 deg, 15% at
   3 deg, 8% at 5 deg, and right within 3% from 10 to 75 deg. Fixed: `celestial/src/moonlight.rs`.
2. **Moonlight too yellow.** The colour came from a blackbody with the Moon's B-V. The Moon is
   reddened sunlight, not a glowing body: blue over red is 0.64, not 0.54. Fixed in the same law,
   with the reddening growing from full to half Moon.
3. The waxing half Moon is 13% brighter than the waning one [2]. Now included.

## How it may be shown

- Moonlit rock (albedo 0.15) has 4 mcd/m2 in July and 18 in January; snow (0.8) has 93. Cones end
  near 5 mcd/m2 (CIE 2010, quoted by Crumey), so the July landscape is grey to the eye, and only the
  January snow is bright enough for a trace of colour.
- The sky is bluer than the moonlight (blue over red 1.3 against 0.64) but at 3 to 30 mcd/m2 a camera
  records that colour and the eye hardly does.
- Eye observer, reasoned from `eye.rs`: at 15 mcd/m2 cones carry about 4% of the displayed signal and
  mid ground lands near code 60 of 255: dark, not crushed.

## In the app (ran on pod 6, RTX 4090, binary before this change, clear sky, warm 120)

`layers/time-slider/tools/fullmoon.sh`. Share of pixels by display code (0 to 255), camera f/4 to 15 s:

| View | EV100 | 1% / 50% / 99% | Seen |
|---|---|---|---|
| vv014 pose, 2026-07-29T06:00 | -3.6 | 16 / 58 / 133 | like a long exposure photo: blue sky, few stars, trees green |
| olympus-air, same | -3.4 | 3 / 20 / 148 | gullies in moon shadow nearly black |
| Towards the Moon, same | -2.9 | 10 / 93 / 197 | burnt-out disc with a halo, ridges fade into bright haze |
| Snow, 2013-01-24T06:00 (gibbous) | -2.7 | 43 / 105 / 162 | snow and rock well apart, forest dark |
| vv014, eye | | 18 / 46 / 70 | grey-blue, nothing crushed |
| Snow, eye | | 39 / 55 / 68 | too flat: note to camera |

Beam and sky at the ground in the app, July, old law: 0.168 and 0.018 lx (floor included); the CPU
models with the old law give 0.165 and 0.020. January 2027 has no snow field: note to season-winter.

## Left open

- Libration (up to 7% [USGS ROLO page]) and eclipses: the law stops at 1.5 deg, so the partial eclipse
  of 28 August 2026 would be drawn as a full Moon.
- The Moon's disc has no maria. Under 1.5 deg no data were used.
- No published chromaticity of a moonlit sky was found tonight: the sky colour is the model's.
