# Rock structure: who wins where, and one set of joint planes (port-rock, 2026-12-25)

Question: at which distance does each method win, and can a block, a relief step and a painted crack fall on
the same line? **Today they cannot: every lane has its own planes, and their distance to the drawn cracks is
that of chance.** `geology/src/joint_net.rs` on `swarm/port-rock` is the shared set. Nothing in it is a picture:
no app build and no render were made for this note. Verdicts are quoted, not mine.

## 1. How far apart the planes are today

Measured on the CPU: middles of block sides in a 300 m box around the anchor, distance to the nearest joint of
the same set that `terrain-b` (e73e04da) draws, down to the size named. "Chance" is the same for random points.
The lanes' own functions ran, `cliffs` with its own bend.

| Lane, blocks | dip joints: median (chance) | strike joints | beds | sides within 5 cm |
|---|---|---|---|---|
| `cliffs` eddc51d1, 6 m | 2.86 m (2.84) | 5.11 (5.24) | 1.26 (1.21) | 0.5 to 2 % |
| `terrain-b-b3` 469118e6, 3 m | 1.35 m (1.36) | 2.55 (2.55) | 0.58 (0.58) | 1 to 6 % |
| `terrain-b-b2` 1a79637f, 11 m | 2.87 m (2.85) | 5.18 (5.20) | 1.22 (1.17) | 0.5 to 3 % |
| `joint_net`, 6 m | 0.00 m (2.82) | 0.00 (5.24) | 0.00 (1.21) | 99.8 % or more |

**`cliffs` copied scout-fracture's walk but starts it from seed 0; the drawing starts from seed 1**
(`cliff.rs` `slabs(0, 0)` and `pcg3d([k0, 0, 0x53])`, `rockface.slang` `j.seed = 1u`). So ADR 0127's "same hashes"
does not give the same planes. Three more differences stay after the seed: its vector bend, its rule for blocks
left whole (one draw for all three sets, the drawing has one per set and more in quiet slabs), and its skew.

## 2. The joint systems

| System | Attitude | Sizes (m) | Address |
|---|---|---|---|
| Tip, `rockface.slang` cells | beds 52.7 toward 340.1 | 32, 16, 4, 1, 0.25, 0.06 | Voronoi, 2^-8 m, joint frame |
| Tip, `quartzite.slang` cracks and `niche.rs` (plants) | vertical, 17.9 and 107.9 | 2, 3.5, 16 | phase mod 64 spacings |
| `scout-fracture`, `terrain-b` `joints.slang` | 52.7 toward 340.1 | 64, 20, 6, 1.6 (0.4, 0.1) | pcg3d walk, seed 1 |
| `cliffs` | same | same first four | same walk, seed 0 |
| `terrain-b-b2` | same, clefts and cross joints turned | 11, then thirds | own hash, 8 km tiles |
| `terrain-b-b3` | same | 12, 3, 0.8 | own hash of plane numbers |
| `cliffs-b2` | same, Lake Blanche 24 toward 50 | beds 13, 3.6, 1.1 | own hash |
| `terrain-a` pages | same (its dip axis has the other sign) | 48, 20, 8, chips 4.5, 2 | 64-bit mix, UTM metres |
| `form-ledges` | same, limestone 18 toward 350 | beds 30, 11, 4.2, 1.6, 0.6 | anchor per level-14 cell |
| `form-slabs`, `rock-granite` | granite 77/148, 66/21, 56/263, sheets | 19, 36 and sheets | own |
| `boulders`, `boulders-b2` | none, a fallen stone has turned | 0.02 to 5 | lattice cells |

The attitude is already shared (`BED_DIP`). Spacing, origin and hash are not.

## 3. Where each one wins

A size shows until it is about 2.75 pixels (terrain-b's own fade). At 3e-4 rad a pixel (vv009's lens) that is
24 km for 20 m, 7.3 km for 6 m, 1.9 km for 1.6 m and 0.5 km for 0.4 m. Seen face on; less at a slant.

| Distance | Wins | Evidence | Loses there |
|---|---|---|---|
| over 3 km (vv014) | `terrain-a` pages for form, `terrain-b-b2`'s march for grain | new page set wins 981827001 and 981827003, modest to moderate, and loses 981827007 modestly (combed). `terrain-b-b2` wins 981847602 modestly and 981847607 | `terrain-a-b2` erosion: old wins clearly, 981833877 and 981833881 (combed). `terrain-b`'s new surface: 981792417 lost clearly, T6 pair lost modestly (grey-green, long cracks gone). `terrain-b-b2`'s critics: big buttresses flattened, boxes like a village on flat ground |
| about 1 km | open | `cliffs` a tie (981804872) | `cliffs-b2` is built for this (tiles to 3 km), no verdict yet |
| 50 to 700 m | real blocks: `terrain-b-b3` | wins all three of its reviews: 981840475 modestly, 981840479, 981840483 moderately. `cliffs` wins 981827428 (mid), 981827434 (300 to 700 m, clearly), then 981838833 modestly and 981838836 moderately | drawn relief alone: "one bulging skin", "candle wax" in the same reviews |
| foot of a wall | undecided | `cliffs` won 981804860, then lost 981827421 (glued slabs, one colour each) and 981838830 narrowly. Drawn surface of `terrain-b` won near, modestly (T6 pair) | |
| talus | `boulders` | new won 981794515 and 981794518, narrowly and modestly | `boulders-b2` (cause, age) has no verdict yet |

The pose of each pair is as its lane or critic names it; `terrain-b-b2`'s two are placed here by the critics' words.

The critic of 981838830 asks for what this note is about: "line them up with the wall's own cracks". The one of
981838833 wants blocks "fitting into each other, separated by cracks instead of standing out".

## 4. Which part solves which half

| Part | Solves | Keep in a combined version |
|---|---|---|
| `terrain-a` pages, 16 m and up | mass, great clefts, cast shadows, horizon | yes: the only one plants, water and the sun march see |
| `terrain-b` / `scout-fracture` `joints.slang` | 1 pixel to 20 m at every distance, filtered means | yes, as the far form of the blocks, with the tip's colours (the losses at vv014 name colour first) |
| `terrain-b-b3` plane cutter | outline, contact, open joints; no block farther out than its lift | yes: exact planes in, closed solid out, no change of shader |
| `cliffs` | pixel finds its plane, so few triangles; streaks, lichen, plants in cracks | its weathering; one of the two block passes should go, they answer the same question |
| `terrain-b-b2` walk of cells | true faces and hidden ledges without geometry, mean light in closed form | `rb_mean_light` for joints under a pixel; its cells only after it reads the shared planes |
| `cliffs-b2` | one closed surface to 3 km, horizon per vertex | the horizon idea; its beds can be the network's third set |
| `boulders-b2` | cause, age and grain of the pile | yes. It needs only the sizes (`SPACING`), not the planes |
| `form-ledges`, `form-slabs` | relief of 32 to 0.5 m from generated heights | thickness close to the network's beds, planes their own: a ledge and a crack agree in size, not in place |

What the reviews ask of `terrain-b-b3` is what the network has: sizes that follow the rock and not the distance,
quiet massive cliffs between broken zones, and the great clefts kept (981840479, 981840483). In the network
two blocks in five are quiet and split less, and every small joint ends on a larger one.

## 5. The shared frame: `joint_net.rs`

- `Net::new()`: anchor and axes of `BED_DIP`, and the drawing's own bend (32 m and 2 m noise) and stray (8 m and 2 m).
- `roots(lo, hi)`, `Cell::split`: every block that meets a box, coarse to fine, integers only.
- `Net::locate(p, level)`: the block a point lies in. `Net::place(cell, f)`: the way back.
- `Net::planes(cell)`: six sides as normal and distance, what a plane cutter needs. `Cell::side` has the joint's
  hash word for its opening, `Cell::h[0]` is the drawing's `id[level]`.

Measured in a small crate with this file and the lanes' own functions, on the L40S pod's CPU:
- Block names equal `joints.rs` at 100,000 of 100,000 points for all six sizes, 64 m to 0.1 m.
- Way back from the walk: 0.002 mm median, 0.24 mm at 99 %.
- `planes()` takes about 38 us a block on one core.
- A flat side leaves the bent joint by 0.27, 0.17 and 0.10 m in the median for 20, 6 and 1.6 m blocks, 0.95, 0.74 and
  0.53 m at 90 %. At 400 m a pixel is 0.12 m. So where blocks hand over to drawn cracks most edges move by a pixel or two;
  close up a flat side and a bent crack still part, and the crack must not be drawn on a block (it is not: `net && !stone`).

**A fault in the drawing found this way:** `terrain-b`'s stray added to the lean folds the walk. In 0.6 % of the
points (23 of 4,000, 1.6 m blocks) the same place of the same block shows up twice. Without the stray there are none,
and flat sides fit better (0.04 m median at 1.6 m).

## 6. First user: `terrain-b-b3`'s blocks on these planes

Branch `swarm/port-rock-b3` (on `terrain-b-b3` e1613212), `STW_OUTCROP_NET=1` with `STW_OUTCROP=1`, off by default:
its cells of 12, 3 and 0.8 m become the network's 20, 6 and 1.6 m blocks. **Nobody has seen a picture of it.** Measured in
the small crate on pod 6:

| | own cells | network |
|---|---|---|
| Points in no block or in two (4,000) | 553 (its test allows 8 and fails on the lane's tip) | 6 m: 222, 1.6 m: 368 |
| One all-rock tile of 153 m: blocks, triangles | 1,074, 24,584 | 184, 4,332 |
| Same tile: size at 10, 50, 90 and 100 % | 1.1, 2.0, 3.3, 5.8 m | 1.9, 3.6, 6.2, 10.6 m |
| Same tile: rock volume | 16,446 m3 | 17,933 m3 |

- Off, the pages of 48 tiles, 16 at each detail, equal the lane's vertex for vertex.
- Time to make a tile is not settled. The pod was too loaded: the same tile took 0.05 to 2.2 s with the lane's own cells. In three quiet
  runs an earlier form that did a little more work took 72 to 75 ms against 48 to 52 ms.
- On, two of the lane's own tests miss their limits, which were set for small blocks: `solids_are_closed` wants more than
  40 blocks in a 19 m tile (it gets about 13), and `cover_equals_the_mask` counts a block only within 9 m of its middle (282 of
  539 rock points; 521 with a reach of 40 m). With that reach 48 points lie more than 4 m outside the mask, against 0: larger blocks
  follow the edge of the rock less well.
- Risk to look for first: the blocks are larger and fewer, so near views may miss the small ones.
- Tried and removed: letting a block that does not suit the ground fall into its parts. It changed the volume by 0.2 %.

## 7. What is not shared yet, and the way there

- **Pages.** `terrain-a`'s 20 and 8 m blocks need the walk in Python (`stack`, `ledges`): the 20 m level of the network
  instead of `cell_of`. It moves every page, so it needs a new set and a vv014 pair. Its frame is in UTM metres with north
  of the grid, the network's in ECEF.
- **Relief march.** `terrain-b-b2`'s cells are cheap because one hash gives one joint. The network's 6 m block takes three
  levels. Path: walk once at the pixel, then march only inside the 20 m block.
- **Other rock.** Granite has no beds, Lake Blanche another dip. `Net` holds Olympus alone. The formation table
  (`col-rocks`, `rock-granite`) has the sets; `Net::new` should then take one.
- **Plants in cracks.** `niche.rs` follows the old vertical 17.9 degree cracks, not these.
