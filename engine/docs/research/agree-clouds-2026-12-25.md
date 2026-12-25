# Do the forms of one cloud agree?

agree-clouds, 2026-12-25. Rule 4 for clouds. Tool: `layers/clouds/examples/agree.rs` (CPU twin of the march, the light in it and the shadow map, on the crate's own `density_at`). Version 1, 00:45: density and slab light. Brightness by distance, step length and shadows follow.

"q2" is swarm/clouds as merged in origin/swarm/train-clouds (f2446f23). "base" is the swarm branch at e72d1570.

## The forms

| Form | Where | Footprint of a sample | Fades into the next |
|---|---|---|---|
| near density: domes with puffs, cirrus fibres, cold deck with relief | `cl_layer_sigma`, clouds_common.slang | below 250 m | `cl_weight(1000 m)`: full at 250 m, gone at 500 m. Cold decks `cl_weight(500 m)`: 125 to 250 m |
| far density: coverage probability x water path of the weather data | same function, `strat` | from 500 m | |
| thin medium: sample lies in the ray as it is | `march_seg`, march.slang | below 250 m | `ica_weight`: from 250 m to 1,000 m |
| cloudy share: p x cloud + (1 - p) x what is behind | `march_seg`, `ica_close` | from 1,000 m | |
| light, near: single scattering + diffusion term | `cl_light` | up to 16 m seen from above; up to 250 m seen from below | `ws` in `march_seg`: 16 to 256 m from above, 250 to 1,000 m from below |
| light, far: single scattering + slab | `cl_light`, `slab_source` | from there | |
| shadow map | shadow.slang `layer_tau` | texel: 94 m up to 24 km height, 750 m from 192 km | none: always the thin medium |
| sky light on the ground | march.slang `sky_main` | as the view | same march, 8 pieces per ray |

A 1080p view (50 degrees) has 1.73 mrad per march pixel: 2 km = 3.5 m, 20 km = 35 m, 145 km = 250 m, 290 km = 500 m, 580 km = 1,000 m.

## Table 1: density by footprint, same address, same column everywhere, no wind

2,304 columns over 48 km, 96 heights. "Light lost" is the share of straight-down light that a cloud field takes out: 1 - mean exp(-depth), the cover the eye sees.

| Cloud (cover of the data) | Quantity | 12 m | 94 m | 250 m | 330 m | 500 m | 750 m | 1 km | 3 km |
|---|---|---|---|---|---|---|---|---|---|
| Cumulus 0.35, q2 | mean optical depth | 16.4 | 14.7 | 10.9 | 7.4 | 4.7 | 4.6 | 4.6 | 4.9 |
| | light lost, as marched | 0.281 | 0.277 | 0.261 | 0.368 | 0.404 | 0.388 | 0.325 | 0.346 |
| | light lost, thin medium (shadow map) | 0.281 | 0.277 | 0.261 | 0.370 | 0.423 | 0.504 | 0.518 | 0.977 |
| Cumulus 0.15, q2 | mean optical depth | 6.1 | 5.5 | 3.8 | 2.8 | 2.2 | 2.1 | 2.1 | 2.1 |
| | light lost, as marched | 0.123 | 0.120 | 0.111 | 0.183 | 0.203 | 0.193 | 0.145 | 0.149 |
| Cumulus 0.35, base | mean optical depth | 14.6 | 12.9 | 9.3 | 6.4 | 4.7 | 4.6 | 4.6 | 4.9 |
| | light lost, as marched | 0.323 | 0.308 | 0.281 | 0.370 | 0.404 | 0.388 | 0.325 | 0.346 |
| Stratocumulus 0.7, sea | mean optical depth | 6.81 | 6.81 | 6.79 | 6.80 | 6.83 | 6.79 | 6.77 | 7.08 |
| | light lost, as marched | 0.704 | 0.704 | 0.704 | 0.743 | 0.745 | 0.721 | 0.669 | 0.697 |
| Cold deck 0.7 | mean optical depth | 8.27 | 8.23 | 8.22 | 8.24 | 8.27 | 8.31 | 8.33 | 8.25 |
| | light lost, as marched | 0.792 | 0.787 | 0.731 | 0.766 | 0.766 | 0.755 | 0.713 | 0.713 |
| Cirrus 0.35, q2 | mean optical depth | 0.065 | 0.065 | 0.048 | 0.219 | 0.489 | 0.485 | 0.482 | 0.478 |
| | light lost, as marched | 0.051 | 0.050 | 0.041 | 0.165 | 0.277 | 0.282 | 0.285 | 0.293 |
| Cirrostratus 0.95 | mean optical depth | 1.31 | 1.32 | 1.30 | 1.30 | 1.30 | 1.30 | 1.29 | 1.30 |
| | light lost, as marched | 0.612 | 0.617 | 0.667 | 0.705 | 0.706 | 0.719 | 0.749 | 0.805 |

Faults, worst first:
1. **Cirrus** is 7.5 times thicker from 500 m on (0.065 to 0.489) and takes 5 times as much light. Owner of the fix: fu-clouds.
2. **Cumulus** loses a factor 3.5 of its optical depth from near to far (16.4 to 4.7), and takes 0.40 instead of 0.28 of the light at 500 m per pixel. Two causes: the near form has adiabatic water, the far form the water path of the data; and between 250 and 1,000 m the far form is a thin medium that is spread over the gaps.
3. The near cumulus already loses a third of its depth from 12 to 250 m (16.4 to 10.9): its soft edge grows inward with the footprint.
4. **Shadow map**: as a thin medium it takes 0.50 of the light at 750 m texels where the clouds cover 0.28.
5. Stratocumulus and the cold deck keep their optical depth within 1.5 %, and their light within 6 points.

## Table 2: does the light add up?

Uniform liquid slab, sun only, black ground and sky, share of the sun on a level card. DISORT: `bench/refs/public/clouds/slab_disort_rgb.csv` (550 nm, 8.5 um); a cloud absorbs almost nothing here, so the true sum is 1.00.

| Optical depth, sun zenith | | reflected | through, scattered | through, direct | sum |
|---|---|---|---|---|---|
| 1, 0 deg | DISORT | 0.04 | 0.59 | 0.37 | 1.00 |
| | near (3.5 m) | 0.05 | 0.26 | 0.37 | 0.68 |
| | far (2 km) | 0.16 | 0.86 | 0.37 | 1.39 |
| 4, 0 deg | DISORT | 0.18 | 0.80 | 0.02 | 1.00 |
| | near | 0.06 | 0.20 | 0.02 | 0.28 |
| | near seen at 128 m | 0.21 | 0.14 | 0.02 | 0.37 |
| | far | 0.28 | 0.92 | 0.02 | 1.22 |
| 16, 0 deg | DISORT | 0.54 | 0.46 | 0 | 1.00 |
| | near | 0.08 | 0.13 | 0 | 0.21 |
| | near seen at 128 m | 0.45 | 0.09 | 0 | 0.54 |
| | far | 0.56 | 0.58 | 0 | 1.14 |
| 64, 0 deg | DISORT | 0.84 | 0.16 | 0 | 1.00 |
| | near | 0.45 | 0.10 | 0 | 0.55 |
| | far | 0.75 | 0.37 | 0 | 1.12 |
| 16, 60 deg | DISORT | 0.69 | 0.31 | 0 | 1.00 |
| | near | 0.14 | 0.13 | 0 | 0.28 |
| | far | 0.67 | 0.37 | 0 | 1.04 |
| 64, 60 deg | DISORT | 0.89 | 0.11 | 0 | 1.00 |
| | near | 0.88 | 0.10 | 0 | 0.98 |
| | far | 0.80 | 0.24 | 0 | 1.04 |

The slab is 1 km deep, so optical depth 16 is an extinction of 0.016 per m, thin for cumulus. **The near light loses 45 to 79 % of the sun in cloud thinner than 0.03 per m**: `dprob` in `cl_light` scales the scattered light with the local extinction (full at 0.08 per m), and nothing gives the rest back. It is right only for dense cloud under a slanting sun. The far light makes 4 to 39 % too much, because the slab already holds all scattered light and the single scattering is added on top.

## How the twin was checked

- Density: it is `density_at`, which `tests/gpu_density.rs` holds equal to the shader (0.36 % of the peak, clouds lane).
- March and light: written out by hand from march.slang at e72d1570, without the storm and upslope branches. Owner pose, 21:00: opaque cloud 18.0 / 17.1 / 13.4 / 13.0 W/m2/sr at 15-30 / 30-45 / 45-60 / 60-90 degrees from the Sun, shade-truth measured 19 / 18 / 13 / 12 in the engine. Within 15 degrees of the Sun it gives 11.7 against 22, so do not use it there. Sky light on a level card 26.1 against 29.3: the twin takes the clear sky as uniform.
