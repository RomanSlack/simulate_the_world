# Do the forms of one cloud agree?

agree-clouds, 2026-12-25. Rule 4 for clouds. Tool: `layers/clouds/examples/agree.rs` (CPU twin of the march, the light in it and the shadow map, on the crate's own `density_at`). Version 3, 01:15: density, slab light, brightness by distance, step length, shadows, and the density after the repairs. Tables 1 to 5 were measured before the repairs.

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

The slab is 1 km deep, so optical depth 16 is an extinction of 0.016 per m, thin for cumulus. **The near light loses 32 to 79 % of the sun in cloud thinner than 0.03 per m**: `dprob` in `cl_light` scales the scattered light with the local extinction (full at 0.08 per m), and nothing gives the rest back. It is right only for dense cloud under a slanting sun. The far light makes 4 to 39 % too much, because the slab already holds all scattered light and the single scattering is added on top.

## Table 3: one cloud seen from 2 to 800 km (q2, before the repairs)

Sun 45 degrees high, behind the viewer / in front. Cloud brightness is linear radiance over cloud share, sun = 1 on a level card facing it, white light: the march gives the three colours one common factor for sunlight, so colour ratios change only through the air. Sun at 20 and 65 degrees: run `agree dist`.

| Cloud, view | | 2 km | 20 km | 60 km | 200 km | 800 km |
|---|---|---|---|---|---|---|
| Cumulus 0.35, 35 deg down | cloud share | 0.31 | 0.32 | 0.31 | 0.49 | 0.37 |
| | brightness | .137 / .116 | .102 / .082 | .094 / .075 | .107 / .100 | .140 / .134 |
| Cumulus 0.35, from below, 25 deg up | cloud share | 0.34 | 0.34 | 0.33 | 0.56 | 0.41 |
| | brightness | .051 / .054 | .050 / .050 | .040 / .034 | .035 / .058 | .116 / .116 |
| Stratocumulus 0.7, 35 deg down | cloud share | 0.70 | 0.72 | 0.73 | 0.77 | 0.61 |
| | brightness | .072 / .069 | .094 / .091 | .112 / .108 | .117 / .112 | .137 / .130 |
| Stratocumulus 0.7, from below | cloud share | 0.72 | 0.72 | 0.72 | 0.76 | 0.39 |
| | brightness | .048 / .055 | .048 / .054 | .057 / .064 | .063 / .081 | .127 / .122 |
| Cirrostratus 0.95, 35 deg down | cloud share | 0.82 | 0.82 | 0.82 | 0.86 | 0.89 |
| | brightness | .061 / .072 | .069 / .079 | .084 / .094 | .084 / .094 | .091 / .104 |

- Stratocumulus from above is 1.6 times brighter at 60 km than at 2 km and 1.9 times at 800 km: the near light loses what Table 2 shows. The step sits between 2 and 60 km, on the slope from single scattering to slab.
- Cumulus from above loses 26 % from 2 to 20 km and wins it back by 800 km.
- From below at 800 km (not reached from the ground, the horizon is nearer) the slab light makes the underside 2 to 3 times brighter.

## Table 4: does the step length change the cloud?

Share of the view covered / brightness of the cloud, sun at 45 degrees behind. Reference: 1,024 steps.

| Cloud, view | km | as shipped (128) | 64 steps | 1,024 steps |
|---|---|---|---|---|
| Cumulus 0.35, straight down | 2 | .260 / .130 | .250 / .133 | .262 / .130 |
| | 60 | .255 / .090 | .253 / .086 | .254 / .094 |
| | 800 | .326 / .146 | .326 / .144 | .326 / .144 |
| Cumulus 0.35, 25 deg up | 20 | .333 / .052 | .329 / .052 | .333 / .051 |
| | 800 | .410 / .116 | .438 / .116 | .443 / .116 |
| Stratocumulus 0.7, straight down | 2 | .673 / .063 | **.586** / .062 | .674 / .064 |
| | 60 | .677 / .115 | .676 / .110 | .674 / .124 |
| | 200 | **.670** / .119 | .715 / .124 | .716 / .126 |
| | 800 | **.606** / .137 | .672 / .131 | .671 / .128 |
| Stratocumulus 0.7, 25 deg up | 60 | .707 / **.057** | .706 / .064 | .704 / .049 |
| | 200 | .749 / **.064** | .747 / .064 | .749 / .053 |
| | 800 | **.392** / .127 | .677 / .129 | .691 / .130 |

- Cumulus holds: the shipped march is within 1 point of cover and 5 % of brightness wherever a camera can stand.
- **Thin decks (500 m) are missed from far away**: from 200 km on the shipped step is longer than the deck, and 5 to 7 points of cover are lost straight down. A fixed 64 steps does better there than the shipped length, so the limit on the step (footprint) is the cause, not the number of steps.
- Light: the slab weight is read per step, so stratocumulus seen from below at 60 to 200 km comes out 17 to 20 % too bright with the shipped step.
- For cost-clouds-march: 64 steps instead of 128 costs 9 points of stratocumulus cover straight down at 2 km. Cumulus loses 1 point.

## Table 5: does the shadow lie under the cloud, and is it as dark as the cloud?

Share of sunlight that reaches the ground (1.4 km), beam through the near form in 20 m steps against the map, cumulus 0.35, q2, 1,600 points. Same points, so the correlation tells whether the shadow lies where the cloud stands.

| Sun | near form | map, 94 m texels | 188 m | 750 m (camera above 192 km) | correlation, same order |
|---|---|---|---|---|---|
| 65 deg | 0.709 | 0.716 | 0.729 | 0.483 | 0.99 / 0.98 / 0.69 |
| 45 deg | 0.711 | 0.716 | 0.724 | 0.447 | 0.99 / 0.98 / 0.63 |
| 20 deg | 0.630 | 0.636 | 0.650 | 0.299 | 0.99 / 0.97 / 0.55 |
| 10 deg | 0.492 | 0.506 | 0.529 | 0.115 | 0.98 / 0.95 / 0.39 |

Up to 188 m the map agrees within 4 points. The wide map from high cameras takes 1.8 to 1.9 times too much light at 20 degrees and up. This is the CPU form of the map: how the GPU places and moves it is measured by air-cloudshadow (d1051d89).

## Table 6: after the repairs on swarm/agree-clouds (on swarm/clouds 1786cc1e)

1,600 columns. Same tool, so compare with Table 1.

| Cloud | Quantity | 12 m | 94 m | 250 m | 330 m | 500 m | 750 m | 1 km | 3 km |
|---|---|---|---|---|---|---|---|---|---|
| Cumulus 0.35 | mean optical depth | 16.0 | 16.1 | 16.2 | 15.9 | 15.3 | 15.4 | 15.4 | 16.3 |
| | light lost, as marched | 0.281 | 0.282 | 0.298 | 0.392 | 0.322 | 0.326 | 0.328 | 0.346 |
| Cumulus 0.15 | mean optical depth | 5.7 | 5.8 | 5.7 | 5.8 | 6.1 | 5.9 | 5.8 | 6.0 |
| | light lost, as marched | 0.111 | 0.112 | 0.121 | 0.188 | 0.148 | 0.146 | 0.144 | 0.149 |
| Stratocumulus 0.7, sea | light lost, as marched | 0.696 | 0.696 | 0.697 | 0.726 | 0.673 | 0.671 | 0.670 | 0.697 |
| Cold deck 0.7 | light lost, as marched | 0.795 | 0.789 | 0.732 | 0.757 | 0.708 | 0.711 | 0.714 | 0.713 |
| Cirrus 0.35 (repair of the clouds lane) | mean optical depth | 0.056 | 0.058 | 0.056 | 0.056 | 0.059 | 0.059 | 0.058 | 0.058 |
| Cirrostratus 0.95 | light lost, as marched | 0.600 | 0.602 | 0.659 | 0.712 | 0.729 | 0.747 | 0.749 | 0.805 |

- Cumulus: the optical depth stays within 5 % at every footprint (before: 3.5 times thinner). Three changes: the far form takes the mean depth of the near domes (`cumulus_tau`), the skin of a dome widens to both sides with the footprint, and the split into cloud and gap is complete at 500 m instead of 1,000 m.
- Left: a band around 330 m per pixel (about 190 km away) where 0.39 of the light is taken instead of 0.28 to 0.32: near and far density are added there, and the far share still fills the gaps. With the split complete at 330 m the band falls to 0.30, but cirrostratus rises to 0.79 there (0.66 at 250 m, 0.73 at 500 m). Not applied; next try: 330 m for the two lower layers only (trial a4).
- Left: cirrostratus 0.95 closes with distance (0.60 to 0.73 to 0.81), the cold deck opens (0.80 to 0.71).

Shadow map with the footprint held at 187.5 m (cumulus 0.35; light through, near form / map / map with 750 m footprint): 65 degrees 0.725 / 0.718 / 0.413; 45 degrees 0.705 / 0.693 / 0.384; 20 degrees 0.633 / 0.608 / 0.238; 10 degrees 0.487 / 0.454 / 0.077.

Price of the denser far cumulus: it no longer has the water path of ERA5 over land but that of the domes up close (cover 0.35, 2.5 km deep: 3.3 times more). Which of the two is right is a question for satellite pictures (NOTE to orbit).

Not checked: the brightness of the repaired clouds, the engine picture, the GPU time, and the crate tests (their build ran out of time).

## How the twin was checked

- Density: it is `density_at`, which `tests/gpu_density.rs` holds equal to the shader (0.36 % of the peak, clouds lane).
- March and light: written out by hand from march.slang at e72d1570, without the storm and upslope branches. Owner pose, 21:00: opaque cloud 18.0 / 17.1 / 13.4 / 13.0 W/m2/sr at 15-30 / 30-45 / 45-60 / 60-90 degrees from the Sun, shade-truth measured 19 / 18 / 13 / 12 in the engine. Within 15 degrees of the Sun it gives 11.7 against 22, so do not use it there. Sky light on a level card 26.1 against 29.3: the twin takes the clear sky as uniform.
