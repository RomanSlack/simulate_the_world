# Band 10 cm to 3 cm: gravel, crumbs, litter, spalls and cracks, 1 to 10 m from the eye

Lane band-10-3cm, 2026-12-25. **M** measured here, **R** read in the code, **D** derived, **E** estimate. "Merged" is the
base of this branch. One pixel is about 1.1 mrad: 5 cm is 45 px at 1 m, 4.5 px at 10 m, 1 px at 45 m. On level ground
seen from 1.7 m the footprint stretches along the view, so the change from drawn pieces to their mean falls at 4 to 16 m.

## 1. What draws here today

| Ground | Merged code | Kind | Size of it | How it fades |
|---|---|---|---|---|
| Rock | `geology/shaders/rockface.slang` level 4 (6.25 cm blocks), called at the end of `rock_face` | real structure, painted: tilt 0.20 rad, joint up to 2 mm, step shadow; no height in the depth buffer | step range 6 mm (1.7 mm rms, D) | 4 to 2 footprints, to a fixed 0.93 tone |
| Rock | same file, "granular relief": noise cells w = 3, 4 (3.1 and 6.2 cm) | plain noise that slides with distance; band-3-1cm now fixes w = 1 to 3 to the planet | slope 0.20 x noise | 2 octaves above the pixel only |
| Talus | `terrain-micro/src/talus.rs` classes 0 to 2 (b axis 1.8 to 14 cm) | real stones, meshes | full height | shrink from 5 to 2.5 px |
| Talus, `--micro` only (off by default) | `terrain-micro/shaders/micro.slang` octaves 12.5, 6.2, 3.1 cm (cover 0.48, 0.43, 0.33) | real stones, ray marched | 0.3 x size | tables per level keep albedo, sun and sky light (`src/tables.rs`): the one chain here that was built right |
| Soil under steppe | `ground-litter/shaders/steppe_floor.slang`: stones in 7.3 and 3.7 cm cells (3 to 4 cm at most), crust plates 7 cm, straw to 30 cm, one noise at 7 cm | real pieces, painted | 0 mm height; slope 0.14 rms from the 7 cm noise (M) | 0.1 to 0.6 footprint per cell. **It did not keep its mean: section 3** |
| Forest floor | `ground-litter/shaders/forest_floor.slang`: leaves in 3.7 and 7.3 cm cells | real pieces, painted | 0 mm, slope 0.37 rms (M) | same fault |
| Turf | `grass/shaders/grass.slang` blades; the two floors above show between them | real plants | plants | 54 m |
| All bare ground | `materials/src/lib.rs` octaves w = 3, 4 | plain noise: tone 6 %, slope 0.11 to 0.10 | 0 mm | 4 to 2 footprints, into roughness; but relief is also taken out above 32 footprints, so inside 1 m a 3 to 10 cm cell has no slope (R) |
| Terrain mesh | `terrain/shaders/terrain.slang` octaves | plain noise | 2.8 mm rms at 10 cm, 0.8 mm at 3 cm on 35 degrees, a tenth of it on level ground (D) | mesh level |

Waiting on branches: `soil` (ADR 0128, `soil_gen.slang`): marched height with stones, clods, cracks, prints. In this band
**1.24 mm rms on its mean soil, 1.09 on cracked clay, 1.22 on sandy loam (M)**. It fills the emptiest place, the height of
soil; I do not write a second one. `conifer-near` (needles, cones, twigs), `boulders-b2` (loose stones with the talus).

## 2. What is there in reality

- Rough joint faces, slope rms in both directions together at 31 mm steps: granite 0.04 to 0.08, aplite 0.12 (M by band-10-1mm
  from the ten Barton and Choubey profiles). Rock here: 0.20 rad tilt for its blocks, higher, but blocks are breaks, not one joint face.
- Soil height, rms per octave at 6 cm: 0.8 mm foothill, 1.4 mm fan, 1.2 mm steep ground (D: the 1 to 2 m lidar numbers of
  research/05 carried down with their own spectral slopes, through band-30-10cm's 12.5 to 25 cm values; five octaves of extrapolation,
  so only the order of size). The soil branch has 0.95 mm per octave: right.
- Old grass litter 0.153 / 0.115 / 0.078, dry valley soil 0.236 / 0.186 / 0.134 (measured-optics.md). The steppe floor's near mean
  is 0.167 / 0.120 / 0.077 (M): between the two and close to litter. Its far mean was 0.206 / 0.154 / 0.095.

## 3. The chain: does a pixel show the mean of the ground it covers?

`tools/bands/chain.sh` compiles the shipped shader for the CPU (slangc -target cpp), asks it for thousands of places at one
footprint and compares with the mean of 144 samples of 0.9 mm inside the same footprints. Exit 1 past 3 %. Sun at 45 degrees.
Light over truth, 3,000 places before and 1,500 after (M):

| Footprint | steppe before | after | under a tuft before | after | forest before | after |
|---|---|---|---|---|---|---|
| 4 mm | 1.00 | 1.00 | 0.96 | 0.98 | 1.02 | 0.99 |
| 8 mm | 1.19 | 0.98 | 1.25 | 0.98 | 1.04 | 0.99 |
| 16 mm | 1.31 | 0.99 | 1.48 | 1.00 | 1.14 | 1.00 |
| 32 mm | 1.34 | 1.02 | 1.51 | 1.01 | 1.37 | 1.02 |
| 126 mm | 1.34 | 1.02 | 1.51 | 1.02 | 1.47 | 1.01 |

So the open ground got a third to a half brighter in a ring a few metres from the feet. The contrast between neighbouring
pixels went wrong with it: at 45 mm steppe 0.09 of the mean against 0.22 in truth, now 0.22; place by place r 0.54, now 0.85.
Causes, each fixed in place, `FLOOR_MEAN 0` gives the old look:
1. **Straw.** Drawn straws cover about 4 % of open steppe (area of the drawn shapes, D); their far stand-in covered 35 %.
2. **Straw tone.** `1 - .18 |y| / w` has no upper bound: a pixel wider than a thin straw got a darkened, even negative colour.
3. **Shade.** The dark gaps between leaves (light 0.57 of open) and beside straws went to 1.
4. **Facets.** Slopes too small to draw took 4 to 5 % of the light, then gave it back. `open` now keeps that loss.
5. **Lumps.** The threshold for dark crust narrowed as the 7 cm lumps faded, so crust went missing.

Not fixed: forest contrast at 22 to 45 mm (0.36 and 0.25 against 0.53 and 0.40): leaves fade at 0.22 to 0.6 of their cell
and could stay to about 1. That is nine more hashes per layer in that ring, so it needs a timing run.
Which end is right? The near one: it follows the photographs at the feet, and its mean is that of old grass litter (section 2).
**No picture was made** (no builds allowed in this wave): the far steppe and forest ground gets 25 to 35 % darker wherever it shows
between plants, and the canopy's colour was tuned (`CANOPY_CAL`) with the bright ground under it. That needs a look and a blind verdict.

Rock, same tool (`chain.sh 800 rock`, 45 degree quartzite): within 1.3 % up to 16 mm, 4.6 % low at 32 mm, 7 % low at 126 mm, 24 % low
at 16 m. Cause: each level leaves a tone of 0.93 when it fades, and what it really leaves is 0.96 to 0.98 for the 1 m, 25 cm and 6 cm levels.
swarm/agree-rock found the same on its own (0.986, plus the facets) and fixed it. Nothing to add.

## 4. Things that exist but are not seen, and means that drift (litter and tufts, 01:05)

All run on the CPU, no pictures. Lines and fixes are in the notes to litter-union, grass and soil (`/data/stw/swarm/live/NOTE-band-10-3cm-to-*`).

| What | Size | State |
|---|---|---|
| Straw with a share under 1/7 lay only part-buried (`sf_straw`) | share .10 seen as .035, .23 as .16 | fixed here, `FLOOR_MEAN`; the table above holds with it (worst 0.973) |
| Leaves of `litter_floor` become their mean at half their own length | aspen contrast at 22 mm .06, truth .56 | one number, tested: .56; note |
| Seedlings (`mesh.rs`) lose leaf area with each level | sprout 1 / .69 / .44, sapling 1 / .54 / .55 | sprout fix tested; note |
| Seedlings end at 45 m with nothing in their place | oak: about 15 % of the ground at 30 degrees (estimate) | note |
| Tuft foot goes to one constant for all profiles | thatch .44 to .63 by profile, then .32 | table in the note (`tuft_foot.py`) |
| Tuft map keeps one tuft per 25 cm | bluegrass 48 to 75 %, Geyer sedge 60 % without a foot in dense profiles | note, low priority |
| Mean colour of `litter_floor`, chances of dead wood, cones, stones | within 3.3 %, none cut but mounds in dense aspen | clean |

Under aspen the straw floor is not used, so its thatch does not matter there.

## 5. The soil tile (swarm/soil with band-30-10cm's stones, `tools/bands/soil.sh`)

Light against the 0.5 mm texel, 4 patches of 0.5 m. The last column of each pair is worked out from the first (one factor), not run.

| Texel | loam | with the line | clay | with | sandy loam | with |
|---|---|---|---|---|---|---|
| 1 mm | +4 % | -3 % | +3 % | -4 % | +3 % | -3 % |
| 4 mm | +9 % | -3 % | +6 % | -6 % | +7 % | -5 % |
| 16 mm | +18 % | +3 % | +10 % | -4 % | +12 % | -2 % |
| 31 mm | +20 % | +5 % | +9 % | -5 % | +13 % | -2 % |

Colour itself holds within 5 %, so what drifts is the shade of relief finer than the texel. The line: `g.rgb *= 1.0 - 0.13 * (1.0 - UNIT / t);`.
Mean height falls 7 % on loam, rises 16 % on clay (0.5 mm, cracks closing). Roughness of the band, rms per octave at 0.5 mm texels:
5.5 to 10 cm 3.15 mm, 3 to 5.5 cm 1.52 mm on loam; above it 10 to 16 cm 4.59, below it 1.5 to 3 cm 0.90. Each octave is about half
to two thirds of the one above, so the band sits on one line with both neighbours. It holds to a texel of 16 mm (0.98 of it).

## 6. Seen, not fixed

`materials` drops relief of cells wider than 32 pixels because the mesh is said to carry it. On level ground the mesh has about a tenth
of that height (read, not run), so 3 to 10 cm relief vanishes within 1 to 2 m of the eye wherever the soil tile does not draw.
Tried and dropped: a straw stand-in of 5 % for the soil tile's 30 %. Alone it helped, with band-30-10cm's stones the colour already holds.

## 7. Constants tuned over the bright floor (for the FLOOR_MEAN session)

Read, not run, except where it says so. Nothing was changed but the switch: `FLOOR_MEAN` is 0 by default since this commit.
Lines are at the swarm tip 5d9e9faa3 unless a branch is named.

**Where the floor is seen at all.** Only `canopy_main` (grass) draws it. That pass fades out from 6.5 to 8.5 km (grass.slang:2366), and swarm/slopes
b6a8ee6eb also ends it at 70 to 200 m on ground steeper than about 8 to 14 degrees. So nothing matched to the slopes of vv001 (12.1 to 14.6 km) or
vv009 (11.1 to 13.5 km, both from the stored distance maps) ever had this floor under it. Seen flat, the grass hides the floor as well: at 10 degrees
about 0.8 of the ground, near 1 degree practically all (xc-grass). The bright floor exists since 84401c87d (12-24 21:07); older constants had a flat ground colour.

| Where | Constant, value | Matched to | Bright floor under it? | If the floor gets 25 to 35 % darker | Sure |
|---|---|---|---|---|---|
| grass.slang:194 | `CANOPY_CAL` 1.10 1.02 1.03 | "with the new tussock colours the field drifted from linear r/g 1.30, b/g 0.45 at 10 to 30 m to 1.08, 0.37 past 100 m; the 17 wide-native-field photos hold r/g 1.23, b/g 0.39" (b13b45f63, 12-24 22:10; before 1.25 1.16 1.17) | yes, strongest at 10 to 30 m, hardly at 100 m from standing height | stay or a little down (0 to 5 %), hue again; judge from above, not from standing height | medium |
| grass.slang:2217 | far canopy fill 0.5 from 150 to 600 m | "with the sparse fill the reddish terrain albedo showed through on Olympus (b7)" (b2a647d14, 22:38) | yes | down, towards the profile's own fill: this hid a ground that was too bright. First one to retest | medium |
| grass.slang:2188 | canopy sun loss .60 to .84, back to 1 at 300 to 900 m | "a pale strip under a low sun"; "far slopes were balanced without it" (b2a647d14) | yes | up a little near; the return to 1 may no longer be needed. xc-grass wants about .65 at 45 degrees for another reason: settle that first | low |
| grass.slang:184, :2224 | `PATCH_CURE` 1.8, and 0.67 of it past 150 to 900 m | "at full strength they turned rust red on Olympus (b10)" (b2a647d14) | yes | the cap may go up; the hue came from the leaves, so perhaps not at all | low |
| grass.slang:830 | `drift_tint` .90 .78 .77 | cheatgrass, "measured G/R .68" | yes, but matched to a measurement | stay | high |
| grass.slang:2298 | `foot_mean` .80 .86 .32 | nothing named (730460af1, 21:25) | yes | not by this: replace it with the measured means (note to grass) | high |
| grass.slang:200, :199 | `SHRUB_REFL` .105 .092 .058; `SHRUB_COVER` | sagebrush spectra shape; LANDFIRE cover (b13b45f63; before .10 .11 .075) | yes for the colour, no for the cover | stay; look at sagebrush against the ground, it will stand out less | medium |
| grass.slang:1511 | soil under the blades .20 .16 .11 in `foliage_gain` | the CPU path tracer (320f53dac, 21:37) | no: an assumed soil, not the drawn floor | down with the floor to stay consistent; the whole soil share is about 6 to 12 % of a blade's light, so 2 to 4 % | medium |
| species.rs:75, :113 to 118 | `STRAW` .33 .235 .112; `ground` per profile; `fill` | 7 measured samples and the photos' redness; "placeholders"; blades against canopy | straw partly, ground no (older), fill no (cover only) | straw, fill stay. `ground` is the soil under the floor: it was a mean of soil, crust and litter, and the floor now darkens it a second time (times .52 to 1.05). Check that before anything above | medium |
| steppe_floor.slang:185, :216 | soil factor .52 .47 .42 to 1.05 1.02 .98; mean straw .26 .208 .125 | by eye, photos at the feet | is the floor | stay: section 3 took the near end as right | medium |
| duff.slang:55 | far tint .51 .86 .55 | the look of the drawn herbs at 10 to 19 m (c92861cef or before, 12-13) | no | stay; litter-union replaces this floor | high |
| litter_app.slang:47 (litter-union) | humus .055 .037 .023, sky x (1 - .62 needles) | reasoned | no, does not use this floor | stay | high |
| app.slang:1157 to 1160 | cover gains .91 .88 .88; .30 .32 .33; 1.09 .95 .98 | "score aerial color" (a52d4bb94, 12-12) | no, 12 days older; but they multiply everything drawn before them, the floor too | unknown; look at Olympus from the air | low |
| app.slang:640, :649, :650 | plants by rock .150 .124 .076; brush .80 1.06 .37, cap .072 | vv014, ADR 0120 (f09280298, 12-24 23:59) | partly: vv014's slopes are 2.0 to 3.4 km away, so within the canopy's reach | cap perhaps up a little | low |
| shrubs.slang:478 | oak hue .95 .96 .72 | "vv014's lower slopes (r/g 0.67 to 0.70, b/g 0.46)", ascent-05, crowns from the air (534b67ff9, eae7ae327) | the crowns themselves no, the gaps between them yes | stay | medium |
| shrubs lib.rs:93, :94 | openings `OPEN_Y_MAX` .105, `OPEN_STRAW` .55 | vv009 contrast (17 km) and views from 300 m, "about 2.5 times the canopy" (d670b1046, 22:42, ADR 0122) | vv009 no, 300 m yes where grass lies over the opening | up a little if openings look dark at 300 m to 6 km | low |
| shrubs near.slang:246 | leaves x .66 .62 .66 by 130 m | the crowns behind them, one view, July noon (ADR 0122) | no, leaf against leaf | stay | high |
| steppe.slang:470 to 476 (valley-floor e85c77d34) | soil 1.22 1.20 1.22, straw 1.18 1.10 .96, sage .74 .84 .95, as ratios to the page | terrain's measured albedo; straw: measured grasses (1f1a46218, 509a85ab2) | no, ratios to the page | stay; but blades and floor hand over to it at 15 to 60 m, so expect a brighter ring there: a darker floor is then the wrong side to blame | medium |
| slope_cover.slang:114 (slopes) | forb, straw, shrub, earth | the page keeps the mean; only ratios matter (4433ff892) | no | stay | high |
| soil_gen.slang:326 (soil ecefb74d3) | 0.82 x the survey's dry colour | "a natural surface is darker" than crushed samples | no | stay. The tile replaces the floor near the eye, so floor and tile must agree where it ends: compare them, both now have CPU means | medium |
| terrain albedo pages; materials rock tables | measured (MODIS, HLS, spectra); rock pinned at vv001 and vv009 | measured, or beyond 8.5 km | no | stay | high |

Order for the session: `ground` per profile, then the 0.5 fill, then the canopy sun loss, then `CANOPY_CAL` last, since it corrects what the others leave.

### The check

**The check as asked (slopes of vv001 and vv009) cannot tell 0 from 1**: they are past 8.5 km. They are kept as controls, where both arms must agree
within 1 %. The test is vv014: open grass slopes at 2.2 to 2.6 km. It works on the present tip; **once swarm/slopes merges it will show no difference
either**, so run it before that merge or on a tree without it. Expected difference there: 5 to 10 % (estimate: floor 30 % darker, a quarter of the
ground seen, oak profile). A smaller one is no proof for either value.

Run it from `engine/` of a worktree that holds the tip with the two floor shaders and `tools/bands/floor_photo.py` of swarm/band-10-3cm:

    F=layers/ground-litter/shaders/steppe_floor.slang
    for m in 0 1; do
      sed -i "s/^#define FLOOR_MEAN .*/#define FLOOR_MEAN $m/" $F
      for v in vv014 vv001 vv009; do
        tools/remote bench/mountains/render.sh $v out/mountains/floor$m/$v --grass --shrubs --look off --exif 8,0.005,100
      done
    done
    sed -i "s/^#define FLOOR_MEAN .*/#define FLOOR_MEAN 0/" $F
    for v in vv014 vv001 vv009; do
      python3 tools/bands/floor_photo.py $v out/mountains/floor0/$v/shot-00000.ppm out/mountains/floor1/$v/shot-00000.ppm --sheet out/mountains/$v-masks.png
    done

The last loop needs numpy, PIL and the photos (`--photos DIR`); where Python is not allowed on the desktop, copy the three photos and six renders to a pod.
`--exif` fixes the exposure, so the arms are comparable. The render commands were put together from the scripts, not run.
Both pictures are decoded as sRGB, so a difference between the camera curves of photo and engine stays in the ratio; it is the same for both arms.
Exposure and white balance: a gain per channel from sunlit rock in the same frame, and a second opinion from the sky. If the two disagree by more than
the arms differ, the photo cannot decide. Read it so: `Y engine / photo` nearer 1, on all three slopes and by both matches, is the better floor.
Before believing it, look at the grass share (debug view 2, grass.slang:2351); the slope boxes must be well over 0:
`tools/remote env STW_GRASS_DEBUG=2 bench/mountains/render.sh vv014 out/mountains/share --grass --shrubs --look off --exif 8,0.005,100`

| | Exists | Missing |
|---|---|---|
| Photos | vv001, vv009, vv014 in `$STW_DATA/refs/valley-view/photos` (not on pod 4) | an open slope within 200 m to 2 km with something neutral in it, and one of level steppe from above: the floor shows most there |
| Poses, times, air | `bench/mountains/views.json` | |
| Distances | `$STW_DATA/derived/bench/mountains/*_dist.npy` | |
| Masks | whole mountain region (`score.py`), foothill band (`texture_scale.py`); boxes for open slope, rock and sky in `floor_photo.py`, drawn by hand on the photos | tree and shadow masks for the engine's own picture: its trees stand elsewhere, only pixels under half the median are dropped |
| Neutral surfaces | concrete and ballast boxes in vv001 and vv009 | none in vv014, and the engine draws no concrete: hence rock |

Weak points: the vv009 slope box is hazy brush with little open grass (no better place found in that photo); vv014's camera curve crushes shadows (views.json says so), its slopes were green on 11 June 2008, some shrubs stand in the boxes, and rock has
been tuned on this same photo, so its colour is matched by design. The script ran on the photos against themselves (ratio 1.000); photo values there:
vv014 slopes 1 and 2 Y .104, .131, r/g .71, .74, b/g .43, .38. Near ground (the 10 to 30 m that `CANOPY_CAL` was matched on) has its own tool: `layers/grass/tools/ground_lab.py`.
