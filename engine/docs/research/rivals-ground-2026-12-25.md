# Valley floor, sagebrush, grass, soil, flowers: which form draws what, and where they hand over

Lane port-ground, 2026-12-25, first version 00:30 MST, last 01:25. Read, not rendered by this lane; pictures of the switch by view-home. Branch states: valley-floor 3c5e9150, valley-floor-b2 b2d3d132 (WIP), sage f9dd858b, sage-b2 59af8348 (WIP), grass 119ce349, grass-b2 c9e737f7, grass-b3 ef7ff13d, soil ed76b52a (WIP), ground-cover-b2 721b0489, scout-understory ca396f90, flowers e7fcb29d, flowers-b2 ecb5a156. Colour and cover per band: cause-midband (`live/NOTE-cause-midband-to-grass-...txt`), not repeated here.

"px" is for the owner lens (1,484 px per radian), eye 1.7 m, flat ground, unless a long lens (vv009, 3,467 px per radian) is named.

## 1. Who solves which half of the fault

| Fault | First lane | Rival | Solves which half | Verdict that exists |
|---|---|---|---|---|
| Floor past 100 m reads as smear | valley-floor: ray march through two integer lattices (ADR 0103) | valley-floor-b2: same lattices, plants as triangles (ADR 0168) | First: placement, density, far mean, all kept by the rival. Rival: silhouettes, depth, no ray that runs out of steps, no moss balls | march against older march: new at vv001 (981795553), new narrowly at vv009 (981795549); the later greener step lost narrowly (981824442). b2: none yet |
| Bushes near the eye are mossy balls | sage: 19 grown individuals, own crown lattice (ADR 0126) | sage-b2: wood grown from tufts (`fan.rs`), placed on the steppe's lattices (ADR 0194) | First: leaves, light, seasons, species. Rival: habit of the plant, and one population near and far | sage against the march: new, very clear (981829783) and clear (981829785). b2: none yet |
| Grass at 0 to 54 m reads as straws | grass: blades, new heads, sorted groups | grass-b2: whole tussocks from a generated library (ADR 0175) | First: cost (3.07 to 2.00 ms, owner, L40S shared), order. Rival: form of the plant | grass heads: new twice (981830039, 981830040). b2: none yet |
| Grass at 22 to 285 m is a painted sheet with single marks | grass: far tufts (six wisps per 0.6 m cell) over the canopy colour | grass-b3: layer with depth through the same far tufts (ADR 0181) | Rival solves it on the first lane's addresses and mean colour | none yet |
| Bare ground is flat | soil: baked relief, 8 levels (ADR 0128) | ground-cover-b2: 20-step history that says where straw, gravel and crust lie (ADR 0182) | First: relief, survey colours. Rival: why each part lies where it does; draws with the first one's generator | soil: new at bench-eye, valley-low, bench-low; old at valley-eye, valley-knee, sand-eye (log line n14). b2: none yet |
| Floor under trees | scout-understory: litter, dead wood, seedlings | none | Forest only. Does not draw on open steppe | none |
| Meadow is a lawn with flowers | flowers: species in drifts, only in bloom | flowers-b2: 13 plant communities in leaf, far colour computed from the near meshes (ADR 0195) | Rival: green between the flowers, and near equals far by construction | flowers denser meadow: new, modest (log). b2: none yet |

## 2. The chain that covers the ground at least cost

| Distance | Sagebrush | Grass | Ground between |
|---|---|---|---|
| 0 to 36 m | grown plants (sage, later sage-b2's wood) | blades, or b2's tussocks: one of them | soil relief, placed by b2's history; the grass keeps thatch and litter colour |
| 36 to 56 m | grown | blades fade 22 to 54 m, far tufts take over with 1 - w | soil fades 26 to 56 m |
| 54 to 240 m | grown | far tufts, with b3's layer in place of most wisps | canopy colour |
| **240 to 300 m** | **hand-over by plant** to the march or, if it wins, to b2's drawn plants | far tufts fade **180 to 285 m**, steppe tussocks lie under them | terrain colour times steppe soil ratio |
| to 0.10 to 0.22 m footprint (148 to 326 m; long lens 347 to 763 m) | as above | steppe tussocks fade to their mean | |
| to 0.28 to 0.65 m footprint (415 to 965 m; long lens to 2.2 km, where the ground grid ends) | bushes fade to their mean | mean | |
| to the horizon | mean, stands and head count noise | mean | terrain colour |

Why 240 to 300 m for sagebrush and not nearer:
- The march paints the ground. The far grass wisps are geometry and cover it until 180 to 285 m, so a marched bush in front of that line is there and hidden (cause-midband's table says so: "hidden" from 54 to 240 m).
- The first version of this table and of the switch had 160 to 220 m, because the plants to place and test grow with the square of the distance (at valley-trees 43,193 placed with 220 m, 92,296 with 300 m, 67,494 without the switch). view-home rendered it: a bare rusty strip at 220 to 285 m, r/g 1.07 to 1.10 against .92 to .94 (`live/view-home-08-one-population.jpg`). The saving is not to be had this way.
- It can be had once the far form stands above the wisps: b2's drawn plants write depth, so with them the line can move in to 160 to 220 m. That is the strongest cost argument for valley-floor-b2, and it still needs its own number.

## 3. Drawn twice today

1. **Sagebrush, two populations.** sage plants stand on the 3D crown lattice of `shrubs`, the steppe's on two lattices of the cube-sphere. Without `sage_near` both draw from 15 to 32 m out to 300 m. With it one field of bushes fades out while another fades in at other places. Section 4 removes it.
2. **Grass, two populations from 15 m to about 285 m.** The far tufts (one per level-24 cell, hash 0x8f1bbcdc) and the steppe's tussocks (one per level-24 cell and one per turned cell, hash 7) are different plants. It costs little: `materials` skips pixels that a blade fills, and by cause-midband the grass fills all of them from 54 to 240 m. It shows as a change of plants at 180 to 285 m: 2.2 to 2.7 px in the owner lens, about 5 px in the long lens.
   Not done here. Path: the steppe's unturned tussock lattice has the same cells as the far tufts, so it can take their hash and foot; its turned lattice has no partner and must fade in as the density that the far tufts lack.
3. **valley-floor-b2 beside grass-b3.** Drawn tussocks reach to 0.16 to 0.30 m of footprint (237 to 445 m), b3's layer covers 22 to 285 m. Both on at once is the same grass twice for its full price. If both win: b3 to 180 to 285 m, b2's tussocks only from there on (`steppe_near` for tussocks at 180, 285), its shrubs from `sage_near`.
4. **Straw on the ground, three painters.** The grass floor (`steppe_floor.slang`), soil's straw and the history's heaps. soil n14 settles two of them: where the survey has litter the grass's colour stays and the relief lights it. The history must follow the same rule or it brings back the "rice" the critic saw.
5. **Green between flowers.** flowers-b2 draws leafy herbs where grass still draws its full field. Whether grass gives way under a community is not settled in either branch: open question for flowers-b2.

## 4. What is ported here

`STW_SAGE_PLACE=1` on swarm/port-ground, taken from sage-b2 and put into sage's own form. sage's 19 individuals, leaves, light and seasons stay. Only the place changes.

- `stw_materials::steppe::bushes` (from sage-b2): the CPU twin of `march`. It gives cell, existence, height, radius, tone. The grown plant stands there, and the march starts where the grown one stops.
- Sizes, because a shared place alone would have made the near field as thin as the marched one (cover .05, xc-shrubs): with the switch both forms take cause-midband's sizes, height 0.38 to 1.0 m linear in the hash, radius 0.74 to 0.86 of it. Computed by a crate test: 0.154 plants per m2, mean height 0.69 m, cover .143, at a map share of .50. Utah DWR medians are 0.60 m (benches) and 0.80 m (floor), stands have 10 to 25% cover. The mean for bushes too small to draw follows: straight down it equals their computed cover (.144 against .143; scaling the old constant gave .164, so the old mean is about 14% too high straight down too), from the side it is the old one times 2.32, by area, not checked against marched pixels. So the switch also changes the picture past 240 m: more brush, taller.
- It also answers four of the five steps xc-shrubs found at this line (00:26): density by community (greasewood, salt desert, semi-desert grassland, riparian, foothill shrubland), and the thinning on slopes of 18 to 26 degrees. Both forms now read one map and one slope rule, so they cannot differ.
- Species still follow height and drift as in sage; sage-b2 has two species only. Hollows and aspect are not used, and serviceberry gets the marched size.
- Hand-over 240 to 300 m, one draw per plant: exactly one of the two forms draws it.
- The hand-over number now has its own hash. Before, it was also the plant's place in its cell, so one side of every cell changed first (valley-floor follow-up 11).
- Bushes that `shrubs` draws no longer throw a second, marched shade in the hand-over band (follow-up 10).
- Bare ground inside the line no longer gets the darkening meant for the far mean, which would have drawn a circle at the line (follow-up 9). Beyond the line nothing changes.

Without the switch the grown plants stay where sage has them and hand over at 240 to 300 m, as sage, valley-floor and cause-midband agreed.

Lost: sage's seedlings in empty cells, and the difference between bench and floor heights (4f920000: 0.60 and 0.80 m). That belongs into `march`, its twin and `densities` in one step (the size byte can carry it).

## 5. For the rivals

- valley-floor-b2: use the same hand-over number, `half01(pcg3d(pl.r).y) < smooth01(steppe_sage.x, steppe_sage.y, dist)`, as a yes or no per plant. Now the sage fade is part of `keep`, tested against another number (`.x` of the same hash). The mean cover is right, but some bushes in the band are drawn by both forms and as many by neither. Keep `.x` for thinning.
- sage-b2: `fan.rs` fits on top without change to the placement: it only picks the individual by height.
- Whoever changes `march` or `densities`: the test `bushes_repeat_the_shader` in materials names the line.

## 6. Open

- Pictures of the switch, all by view-home on 59179a92 with the line at 240 to 300 m: the bare strip is gone (r/g at rows 796, 814, 832: .99, 1.02, .99 against 1.07, 1.10, 1.01 with 160 to 220 m). Blind against the switch at 0: valley-trees new, modestly (981856271); home view OLD by a small margin (981856276), because fewer bushes stand there and the rust-orange grass behind them shows. So the switch stays off. Ask again at the home view when the far grass is no longer orange. No timing. The later change of the far mean (3263d558) is in no picture.
- `MAX_PLANTS` (65,536) counts casters and drawn plants together, nearest first, after the view test. 92,296 were placed at valley-trees with the switch, so a view straight down or dense brush could pass the cap and lose the farthest: not tested. sage-b2 7d328dc1 counts them apart: take that.
- Cost known only for single parts: march +1.20 ms at vv009, +0.61 ms at vv001 (L40S, exclusive, before the early exits); grass 2.00 ms (owner, L40S shared); soil 0.28 to 0.32 ms (RTX 4090 shared, 720p). sage: 1.25 ms at the owner view (fastest frames, RTX 4090 shared, its README). sage-b2, grass-b2, grass-b3, valley-floor-b2, ground-cover-b2 and flowers-b2 have no number yet.
- Community sizes and cover in cause-midband and xc-shrubs hold for the switch at 0 only.
- Placement of a full circle runs in the frame after a jump of over 128 m (sage, same here).
