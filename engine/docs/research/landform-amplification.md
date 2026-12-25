# Regenerating mountain landform from 1 m lidar

2026-12-24, scout-landform, for `terrain-a` and `slopes`.
Code: `layers/terrain/tools/landform.py`, tests: `layers/terrain/tools/test_landform.py`.

## What the present method cannot represent

1. **The steep faces are missing from the data.** The USGS lidar specification proposes a separate class (20,
   ignored ground) for vertical, near-vertical and overhanging ground, and keeps it out of the bare-earth
   surface because of ["undesirable interpolation artifacts"](https://www.usgs.gov/ngp-standards-and-specifications/clarify-handling-near-vertical-or-overhanging-surfaces).
   Whether our 2020 and 2023 surveys applied it is not checked. The effect is in our pages either way: on
   ground steeper than 45, 60 and 70 degrees, curvature along the fall is 0.42, 0.26 and 0.14 of the
   curvature across it (Olympus crop, L23). The steeper the rock, the more it is only pleats: that is the
   draped cloth.
2. **One height per cell.** At L23 (1.2 m) a 70 degree face gets one sample per 3.3 m of rock. L24 and L25
   bring that to 1.6 and 0.8 m. Undercuts stay out of reach of height pages: leave them to `terrain-b`'s
   rock face and `boulders`.
3. **Refinement noise has the right amount of relief in the wrong places.** Gaussian noise fitted to the lidar's
   relief in every octave still gives slopes 2.9 degrees off and drains like gravel (table below).
4. **Sideways setbacks alone make it worse.** `wasatch_valley.py` strengthens ribs, and joint blocks on a
   steep face drop whole columns. Both add relief across the slope and none along it. My own first version
   did the same: at double strength Olympus grew spires. Ledges are what breaks a pleat.
5. **`wasatch_rock.py` (6d34af3c) is not seam-free.** `height_preview.frame()` is a least-squares fit over the
   window, so one cell sits up to 0.32 m apart in a 2560 and a 6144 cell window, and every joint moves with
   it. `drainage()` floods from the window's border, so `carve()` differs between overlapping windows by up
   to 0.38 m even 200 cells inside. Harmless with one window per massif, visible the day two windows meet.

## The step

`work()` does one level at its own spacing. All lengths are in cells, because relief here is self-similar
from 1 to 256 m ([research 05](05-wasatch-roughness-spectrum.md)).

- **Rock strength:** three plane sets (beds, a joint across the strike, a ledge joint square to both) cut
  the hill into slabs of hashed thickness, and a hash per block says how far it lies back. Where a face runs
  parallel to the beds nothing changes, so dip slopes stay clean slabs. Attitude: beds dip 52.7 degrees
  toward 340.1 (`scout-fracture`, from the lidar and the UGS map).
- **Ledges:** on steep rock the fall is redistributed into treads and risers along the ledge joint.
- **Soil:** no planes, only lumps that grow with the square of the slope, and water at twice the strength.
- **Water:** stream power, E = K A^0.5 S, with open joints twice to three times as weak. Drainage area counts
  at most 40 cells upstream. Longer valleys are already in the survey, and that bound makes windows agree. A hash per cell chooses between near equal ways
  down (after Rho8, Fairfield and Leymarie 1991, cited from memory), or gullies follow the grid.
- **Gravity:** each block relaxes to the slope its strength can hold.
- **Debris:** at 5 m, bare cliff sheds rubble that runs down the steepest way to 35 degrees, so it fills
  chutes and spills as fans. The thickness is returned (`loose`): it says where talus and boulders belong.
- **How much:** follows the local roughness of the survey, so a quiet slab stays quiet.

The scheme (subdivide, then erode at each scale) is that of
[Schott et al. 2024](https://doi.org/10.1145/3658200) ([code](https://github.com/H-Schott/MultiScaleErosion)),
who combine thermal, stream power and hillslope erosion. New here: strength from oriented beds and joints,
ledges, bounded drainage, and a fit to held-out lidar. I read their abstract and project page, not the full
paper. [Tzathas et al. 2024](https://doi.org/10.1111/cgf.15033) solve stream power analytically with a
multigrid iteration. That is global, so it suits inventing a range better than extending a measured one.

## Proof on held-out lidar

Average the 1.2 m lidar to 9.6 m, rebuild three octaves, compare with the lidar that was hidden. 1.2 km
crops. Olympus set the rock parameters; Twin and Lone set only the soil ones. **Fresh was never used for a
choice:** it is the first crop with a median slope over 25 degrees in a seeded random draw over the survey,
and it turned out to be all soil. "Unbroken fall" is the height lost going straight down from steep rock
(over 53 degrees) before the ground eases under 42 degrees: long means cloth. Fresh has too little rock for it.

| | Lidar | Cubic | Noise, fitted per octave | Landform |
|---|---|---|---|---|
| Olympus: slope p50 / p90 / p99, degrees | 45.6 / 62.8 / 77.6 | 46.3 / 60.4 / 72.8 | 47.7 / 65.2 / 76.0 | 45.9 / 63.0 / 76.0 |
| Olympus: mean distance between slope distributions | 0.00 | 1.29 | 2.94 | 0.51 |
| Olympus: RMS relief in 2-4, 4-8, 8-16 cell octaves, share of lidar | 1.00, 1.00, 1.00 | 0.10, 0.14, 0.57 | 1.07, 1.05, 1.00 | 0.91, 0.70, 0.78 |
| Olympus: curvature along / across the fall, rms per m | 0.076 / 0.156 | 0.036 / 0.077 | 0.138 / 0.254 | 0.082 / 0.157 |
| Olympus: share of cells with 8+ upstream | 0.490 | 0.676 | 0.264 | 0.471 |
| Olympus: median unbroken fall, m | 11.4 | 19.2 | 6.6 | 11.5 |
| Twin: slope p50 / p90 / p99, degrees | 29.1 / 44.1 / 68.2 | 29.0 / 44.1 / 65.2 | 28.3 / 46.9 / 67.2 | 28.5 / 44.3 / 68.5 |
| Twin: mean distance between slope distributions | 0.00 | 0.31 | 1.28 | 0.34 |
| Twin: RMS relief in 2-4, 4-8, 8-16 cell octaves, share of lidar | 1.00, 1.00, 1.00 | 0.11, 0.16, 0.59 | 1.05, 1.03, 1.00 | 1.11, 0.87, 0.91 |
| Twin: curvature along / across the fall, rms per m | 0.048 / 0.080 | 0.020 / 0.037 | 0.074 / 0.108 | 0.043 / 0.074 |
| Twin: share of cells with 8+ upstream | 0.530 | 0.752 | 0.368 | 0.604 |
| Twin: median unbroken fall, m | 11.8 | 20.2 | 10.0 | 11.8 |
| Lone: slope p50 / p90 / p99, degrees | 28.4 / 39.6 / 61.7 | 28.1 / 38.2 / 59.2 | 28.3 / 41.4 / 60.9 | 28.0 / 39.0 / 61.2 |
| Lone: mean distance between slope distributions | 0.00 | 0.66 | 0.88 | 0.42 |
| Lone: RMS relief in 2-4, 4-8, 8-16 cell octaves, share of lidar | 1.00, 1.00, 1.00 | 0.10, 0.16, 0.60 | 1.04, 1.03, 1.00 | 1.15, 0.90, 0.92 |
| Lone: curvature along / across the fall, rms per m | 0.048 / 0.074 | 0.015 / 0.029 | 0.066 / 0.098 | 0.034 / 0.061 |
| Lone: share of cells with 8+ upstream | 0.539 | 0.802 | 0.399 | 0.647 |
| Lone: median unbroken fall, m | 12.0 | 19.2 | 10.1 | 11.0 |
| Fresh: slope p50 / p90 / p99, degrees | 32.3 / 38.0 / 43.8 | 32.3 / 36.0 / 41.2 | 32.4 / 37.7 / 43.1 | 32.1 / 37.9 / 43.8 |
| Fresh: mean distance between slope distributions | 0.00 | 1.12 | 0.19 | 0.23 |
| Fresh: RMS relief in 2-4, 4-8, 8-16 cell octaves, share of lidar | 1.00, 1.00, 1.00 | 0.03, 0.09, 0.55 | 1.00, 1.00, 1.00 | 0.56, 0.88, 1.35 |
| Fresh: curvature along / across the fall, rms per m | 0.041 / 0.053 | 0.009 / 0.020 | 0.036 / 0.065 | 0.028 / 0.049 |
| Fresh: share of cells with 8+ upstream | 0.591 | 0.892 | 0.528 | 0.686 |

On rock (Olympus) the step beats noise and cubic on every row but the octave amplitudes, which the noise was
given. **On plain soil (Fresh) fitted noise is as good or better**, though it has to be told the answer:
its octave amplitudes come from the hidden lidar. What the step does not match: the 4 to 16 cell octaves on
Olympus are 22 to 30% low; on Fresh the 2 to 4 cell octave is 44% low and the 8 to 16 one 35% high; thin
straight cracks across quiet slabs are not predicted at all. One setting (`soil` 4, plain steepest descent)
improved the numbers on Lone and drew parallel scratches along the grid. The picture showed it, the
numbers did not, so look at hillshades too.

## In the live engine

Olympus window of 10 L21 pages, one new level (L24), `terrain-a`'s binary, same flags, L40S. Pages took
100 to 120 s on 5 pod threads. Not timed on the GPU, not reviewed blind. My own reading of the pictures
(`gallery/2026-12-25/scout-landform-02` and `-03`):

- **Fitted defaults:** the near rib gains fine ribs and small ledges in place of smooth folds. Real but modest.
  From the photo pose (vv014) the change can hardly be seen.
- **Bold** (`tread` 0.8, `massif` 1, `repair` 0.9, `rough` 0.4): near rock turns into crags and buttresses, but
  some columns stay smooth curtains, and at vv014 the clean slabs break into short dark bars and the long
  gullies weaken. **Do not ship it as it is.** Next try: bold on L23 and L24 only, with `massif` at 0.2.
- **Much of the stretched look at distance is not in the pages.** The down-slope streaks on the rock in the
  air view look the same with both page sets, which points at the rock material rather than landform. Not isolated yet:
  a render without `--rock` would settle it.

## Limits

- Slopes use one metric matrix per level, taken at 40.65 N 111.77 W: under 1.2% off within 24 km. Beyond
  the Wasatch front, pass a local one.
- The beds are one plane per massif. Folds need an attitude field.
- "Bit for bit" was tested across windows, tiles and thread counts on one machine, not across CPUs.
- The rim of the new L24 pages meets L23 without `fit_rim`. The change fades to zero over 256 cells first.

## What would prove it wrong

Held-out statistics that stop matching on a new massif; or a blind reviewer who prefers the plain lidar.
