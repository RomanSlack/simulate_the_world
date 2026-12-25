# Light shafts: how strong they are, and what they need

Lane air-rays, 2026-12-25. ADR 0305. Everything marked "computed" comes from `cargo run --release -p stw-atmosphere --bin shaft-table` (CPU, the engine's own atmosphere with scaled aerosol).

## What a shaft is

Lit air between shaded air. Its contrast is the sunlight missing from the shaded piece of the view ray over all light on that ray:

`C = sum over the shaded piece of T_view T_sun (s_air P_air + s_aerosol P_aerosol) ds / L`

- The piece is `w / sin(a)` long for a shadow of width w seen at angle a from the sun's direction (or from its opposite). That factor, with the forward peak of the aerosol, decides nearly everything.
- Light scattered more than once does not disappear in the shade.

## A. One shadow, 1 km wide, crossed 10 km away, cloud base 2.7 km up (computed)

Percent darker than the sky beside it; in brackets against a black slope 15 km away. View 4 degrees up. Contrast grows in proportion to the width.

| Sun height | Angle to the sun | AOD 0.05 (clean summer) | 0.10 | 0.30 (hazy) | 0.80 (smoke) |
|---|---|---|---|---|---|
| 45 | 41 | 3.1 (6.9) | 3.7 (6.6) | 4.0 (4.9) | 1.8 (1.8) |
| 45 | 87 | 1.0 (2.5) | 1.1 (2.1) | 1.0 (1.2) | 0.3 (0.3) |
| 45 | 131 | 1.2 (3.5) | 1.3 (2.6) | 1.0 (1.2) | 0.3 (0.3) |
| 12 | 8 | 21 (44) | 23 (42) | 26 (35) | 16 (18) |
| 12 | 45 | 2.8 (7.0) | 3.3 (6.6) | 3.4 (4.6) | 1.1 (1.2) |
| 12 | 89 | 1.1 (3.3) | 1.2 (2.6) | 0.9 (1.2) | 0.2 (0.2) |
| 12 | 164 | 4.3 (14) | 4.5 (11) | 3.3 (4.6) | 0.6 (0.6) |

The visibility literature takes 2% (Koschmieder) or 5% (the weather services' standard) as the smallest contrast an eye finds (secondary sources and search summaries, not the originals). So:

- **Side on, a single shaft of a normal summer day is invisible** (1%). A wide gap (3 km and more) is just visible.
- **Towards a low sun it is plain** (over 20%), and **opposite the sun it is faint but visible** (4%), against dark slopes 14%.
- **More haze does not help.** From AOD 0.05 to 0.3 the contrast against the sky hardly moves, because the background brightens with the shaft. Smoke hides a shaft 10 km away. I expected the opposite; the table says no.
- Gedzelman and Vollmer (Applied Optics 50, F142, 2011; abstract read in summary only) report the brightest rays for about one optical depth on the sunlight's path. That is brightness, not contrast against the sky at a given distance, so it does not contradict the table.

## B. Behind the Wasatch at sunrise (computed)

Crest 8 degrees high and 10 km away, sun 5 degrees above the plain's horizon, observer in the shade. Percent darker than the unshaded haze the engine showed.

| Look | Degrees up | AOD 0.05 | 0.10 | 0.30 | 0.80 |
|---|---|---|---|---|---|
| to the sun, just over the crest | 8.5 | 37 | 37 | 29 | 12 |
| to the sun | 15 | 18 | 17 | 10 | 1.6 |
| to the sun | 40 | 7.9 | 7.5 | 3.3 | 0.2 |
| across | 1 | 24 | 24 | 8 | 0.2 |
| across | 5 | 6.4 | 6.3 | 3.4 | 0.2 |
| opposite | 1 | 6.4 | 7.2 | 3.5 | 0.2 |
| opposite | 10 | 2.9 | 2.6 | 1.1 | 0.1 |

The main effect is not rays but a darker, clearer foot of the sky and of the mountains. Rays appear where the crest is notched.

## C. How many shadow samples (computed)

Froxel slices (k/32)^2 x 128 km out to 46 km, broken cumulus shade of 1 to 3 km cells, 240 view rays, against 20 m steps. Error (rms) in percent of the haze; the shade itself removes 21% (rms) at AOD 0.05.

| Samples per slice | AOD 0.05 | 0.10 | 0.30 | 0.80 |
|---|---|---|---|---|
| 1 | 5.0 | 4.5 | 3.3 | 2.0 |
| 2 | 2.0 | 1.8 | 1.3 | 0.8 |
| 4 (used) | 0.8 | 0.7 | 0.5 | 0.3 |
| 8 | 0.35 | 0.30 | 0.22 | 0.12 |

## Limits

- One aerosol type (OPAC continental clean, scaled). Dust and smoke scatter forward differently.
- air-distance measured that the profile's floor is about 1.8 times too hazy for its column; with a deeper layer the numbers near the ground fall a little.
- No measured shaft contrast was found to test against.
