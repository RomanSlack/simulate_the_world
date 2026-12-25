# Broadleaf trees: do the near and far forms agree? (2026-12-25)

Lane `agree-broadleaf`. Trees read at swarm commit 40c8a450; the lanes `aspen` (883624ed) and
`foliage-light-leaves` (8891ea0f) measured beside it. **Version 3: measured on the CPU, no picture was
rendered for this.**

## How it was measured

`layers/trees-broadleaf/tests/agree.rs` turns `leaves.slang` and `broadleaf.slang` into C++ with
slangc, so the numbers come from the shader text itself, not from a copy of it. `tests/agree/main.cpp`
grows a grove from the real tree library, ray casts it and shades every hit; `tests/agree/sweep.sh`
makes the table. The far form was not run: its mean is pinned by `stand.slang` to ground colour times
Lambert, so it is a constant here.

Numbers are light leaving the grove over light falling on flat ground, linear Rec.709, so the far form
is its own albedo in every row. **Assumed, not the engine's:** sun and sky strength (a clear-sky
formula), and the floor colour 0.070 0.075 0.035. Left out: wind, terrain shadow, horizon,
understory, the cut outline of near leaves. The shader compiled to C++ has not been compared with a
GPU frame. One random grove per row.

## Forms

| Form | Where | Range | Hand-over |
|---|---|---|---|
| Near leaves, every leaf | `trees-broadleaf/shaders/leaves.slang` `leaves_vs`, `leaves_fs` | until a leaf is about 1.5 px | count falls with height in pixels, size grows, leaf area kept |
| Merged leaves | same, `resolved` under 1 | to 2,550 m | sun flecks go to their mean |
| Limbs and trunk | `broadleaf.slang` `bark_fs`, 3 levels | to 2,550 m | by height, 350 and 70 px |
| Thinned aspen stems | `pass.rs`, `place.rs` `clone_keep` | from 230 m | 230 m / distance; on `aspen` at least 35% stay, at true size |
| Shade between trees | tree sun map | 256 m beside the sun ray, 512 m along it | then only the tree's own crown |
| Canopy behind the stems | `trees-conifer/stand/shaders/stand.slang`, weight `w` | 240 to 700 m, full beyond | aspen only |
| Far stand | `stand.slang`, `aspen_far.slang`, `stand/src/lib.rs` | to 30 km | from 2,350 to 2,550 m |
| Forest in the ground colour | terrain June albedo, 80% replaced by `ASPEN_JUNE` in groves | everywhere | |

## Step 1 (worst): neighbours stop shading each other where the sun map ends

The tree sun map is a tube along the sun ray through the camera: 256 m to each side, 512 m each way
along it (`sun_matrix`, `direct_visibility`). It ends at about 250 m when the sun stands in front of
the eye or high, and at about 512 m when the eye looks down-sun. Past it nothing shades a tree but its
own crown. The same grove, eye 40 degrees down, with the map and without it, green of the whole picture:

| | with the map | without | step |
|---|---|---|---|
| Aspen 260 m, sun 45 in front | 0.043 | 0.053 | **+22%** |
| Aspen 700 m, sun 20, behind the eye | 0.092 | 0.132 | **+43%** |
| Aspen 700 m, sun 20, in front | 0.058 | 0.079 | **+36%** |
| Aspen 700 m, sun 45, behind / in front | 0.076 / 0.045 | 0.089 / 0.052 | **+17% / +18%** |
| Aspen 2,000 m, sun 20, behind / in front | 0.084 / 0.064 | 0.106 / 0.081 | **+25% / +26%** |
| Cottonwood mix 260 m, sun 45 in front | 0.038 | 0.044 | **+17%** |
| Cottonwood mix 700 m, sun 20, behind / in front | 0.073 / 0.038 | 0.113 / 0.059 | **+54% / +56%** |
| Cottonwood mix 700 m, sun 45, behind | 0.081 | 0.096 | **+19%** |
| Aspen 260 m, sun 45 in front, lane `aspen` | 0.043 | 0.054 | **+25%** |

Foliage-light's leaves do not change this (aspen 700 m, sun 45, behind: +17%). The limit is 5%.
**Version 2 of this file was wrong here:** it gave steps from 225 to 260 m also for views where the map
still covers the grove (sun behind the eye, and sun 20 in front). `main.cpp` has one switch for the
whole map (`map=1`, `map=0`), not its shape: set it by hand from the tube above.

Two causes, both in `leaves.slang` `leaves_vs`:
1. `mapped` tests the distance from the sun ray only. Looking down-sun past 512 m it still says 1, so a
   tree has neither the map nor its own crown's shade. Read in the code, and seen in the harness: a
   term multiplied by `1 - mapped` changes nothing there. It needs
   `* (1.0 - smoothstep(430.0, 512.0, abs(dot(e, sun))))` with `e` the tree and `sun` the sun direction
   in the same axes. Not tried.
2. Nothing stands for the neighbours. Tried, for aspens, on `aspen` 883624ed:
   `others = K * (crown top - leaf height) / (crown half height * max(sun.z, 0.1))`, added to `far` in
   `clear`. At 260 m, sun in front, against the map's own 0.043 (sun 45) and 0.045 (sun 65):

   | K | 0 | 0.12 | 0.25 | 0.40 |
   |---|---|---|---|---|
   | sun 45 | 0.054 | 0.051 | 0.049 | 0.046 |
   | sun 65 | 0.053 | 0.051 | 0.050 | 0.048 |

   So 0.40 leaves +8% and +7%, and about 0.5 to 0.6 would close it (extrapolated). It is not in the code:
   no picture was made, cause 1 has to go first, and `aspen`'s `afar` factor darkens the same leaves
   from 230 to 700 m and has to be chosen again with it. Cottonwoods need a grove flag from `place.rs`
   first, since one of them may stand alone.

By reading only: the ground has the same gap. `app.slang` takes the far shadow rings only outside the
tube's sides, so down-sun past 512 m the ground gets neither map nor rings.

## Step 2: the colour of the far grove

Near groves just before they hand over (2,000 m), against both far colours:

| Aspen at 2,000 m | red green blue |
|---|---|
| sun 45, behind the eye | 0.061 0.075 0.036 |
| sun 45, in front | 0.039 0.050 0.023 |
| mean of the two | 0.050 0.063 0.030 |
| from above, sun 70 (near the satellite's own view) | 0.044 0.054 0.026 |
| June median of the ground map, communities 4 and 19 | 0.042 0.062 0.0265 |
| far grove with the old `ASPEN_JUNE` (80% of 0.039 0.042 0.022) | 0.040 0.046 0.023 |

Against the mean of front and back light the old far green is 27% low, the map's own colour 1% low.
Those near groves lack their neighbours' shade (step 1). With it their mean is 0.045 0.056 0.027: then the
old green is 18% low and the map's 11% high, so repairing step 1 leaves a smaller step the other way.
From above the old one is 15% low and the map's 15% high, so that view does not decide. The leaves
alone have green over red 1.46, the map 1.47, the old far colour 1.08.
Not decided here: which is the true colour. All airborne forest spectra in measured-optics.md are less
green than the June table, for spruce as for aspen. The change is for agreement.

**Cottonwood mix:** from above at sun 70 the drawn groves are 0.051 0.064 0.028 at 2,000 m. The June
medians of the two mountain riparian communities (16 and 24) are 0.041 0.058 0.025 and 0.051 0.067
0.032: no fault. Community 12 (0.116 0.102 0.065) is mostly grass and cannot be compared.

## Step 3: cloud shade

Trees only, green, 2,000 m, clear value is the mean of front and back light at sun 45. The far form
keeps its ratio to the ground exactly (1.00) when a cloud comes.

| | clear | cloud | cloud over clear |
|---|---|---|---|
| aspen, merged branch | 0.073 | 0.060 | **0.82** |
| aspen, foliage-light | 0.074 | 0.095 | **1.29** |
| cottonwood mix, merged branch | 0.084 | 0.053 | **0.63** |
| cottonwood mix, foliage-light | 0.078 | 0.087 | **1.12** |
| far stand | | | 1.00 |

So in cloud shade near crowns now go 18% (aspen) and 37% (cottonwood mix) too dark against the far
ones, and with foliage-light's leaves 29% and 12% too bright. Two directions of view only, and both depend on the assumed sky strength.

## Smaller differences

- **Light has no direction in the far form.** Near groves at sun 45 are 1.5 times as bright with the sun
  behind the eye as in front (2,000 m); the far mean is Lambert by design (rule 4 against the ground).
- **Bare ground from above:** 47 to 55% at 225, 700 and 2,000 m (one patch size, no step) at a nominal cover of 0.78, because crowns are open and 21%
  of stems are dead; the stand counts 22%. The mean colour hides this, the texture does not.
- Dead stems: no fault for the mean, the satellite colour contains them.
- Far aspen crown size: no fault once `aspen` lands (7.3 m long, 1.9 m radius, against 6.8 and 1.87).
- Valley riparian (community 12) has no cover in the stand: drawn groves end at 2,350 to 2,550 m with
  nothing after them (audit-continuity's finding).

## Not covered

Maple, birch, cherry, snow, leaf-off, autumn colour, far crowns drawn by the stand (0.7 to 2 px).
