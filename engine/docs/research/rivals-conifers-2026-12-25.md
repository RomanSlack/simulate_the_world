# Conifers and broadleaf trees: what each rival solves, and what fits together

**port-conifers, 2026-12-25, version 3.** Read from the branches at 01:07. Verdicts are the blind
critics' (`review/out`, decoded with `review/key`); this lane judged no picture and rendered none.

## Conifers

| Lane (commit) | Its half of the fault | Method | Blind verdict | Cost known |
|---|---|---|---|---|
| conifer-a (landed) | the same trees at every distance | tree map: one tree per 4.5 m cell, decided on the CPU | landed; critics still name equal spikes at even spacing | stand 1.31 ms at vv014, L40S, shared |
| conifer-a-b2 (cf3b13ac7) | **where** trees stand | 36 m blocks spend the measured crown area on groups; lidar ranks the sites | 2 of 3 new. At 2946a7b99 vv014 new by a small margin (trees too big), air lost modestly (clefts of the left ribs empty); at 9e10340f vv014 new modestly, the old one denser. Two repairs since, not judged | CPU only, not logged |
| conifer-a-b3 (09eaf0066) | **what** each tree looks like | light left in 8 directions after neighbours and slope, 32 bits per tree, crown marched as a volume | won 2 of 2 (vv014 modestly, air narrowly) at fe2a285fa | stand 7.3 to 21.4 ms at vv014, RTX PRO 4500, loaded and shared; a cheaper march since, not timed |
| conifer-b (landed) | far crowns under a few pixels | box coverage of a crown in the pixel, reference shares from a table | landed; 5 of its last 8 pairs new | in the 1.31 ms above |
| conifer-near (landed, d624f416d open) | twigs and needles to 420 m | grown shoots, quads per needle, then per shoot | crowns new by a wide margin; bark still open | shoots 4.3 ms in a dense stand, RTX 4090, shared |
| conifer-near-b2 (72681b3e8) | plates and see-through stems near by | limbs grown for light, a shoot is a volume of needles | none yet | not measured |

**What they share:** the map's cell, position, height, species, variant and radius, and the species'
outline, width and base in `near.rs`. b2 changes the first three, b3 the last two. conifer-b's
coverage and b3's march are alternatives for one mapped tree; beyond the map conifer-b stays alone.

## Do b2 and b3 fit together?

**Newer commits not on this branch:** b2 65cafe18d (cracks and ledges first on rock, the cover left over goes to small
trees in cracks) and b3 021ccc93f (rock crowns vary more, denser stand crowns, its own fix for reach plus
lean and for rock heights). Both now turn their half **on** by default. Landing both as they stand brings the
first three faults below: take `placed()` and `trees()` in map.rs, `given_height`, `settle` and `Site::measured` from here. The conflicts
are in groups.rs, map.rs and crowns.rs.

Yes, in one order: place, then shape. b3 reads its neighbours from the finished placement, so groups
give it what an even grid cannot: dark sides inside a group, long low boughs around it. Merging the
two branches as they stand is not enough. These faults only show together, or show in b3 alone:

| Fault | Why | On this branch |
|---|---|---|
| Grouped trees would get no crown | `grouped()` returned before b3's shaping (also reviewer 3) | shaping wraps whichever placement ran |
| Cover drifts from the data | b2 spends the area first, b3 then changes every radius: a crown dark on all sides keeps 0.42 x 0.42 = 18 % of its area | each 8 x 8 cell block gets its placed area back; the neighbours only share it out |
| Measured heights shrink | b3 takes 12 to 44 % off for lost tops, 20 % on rock; b2's lidar height is what stands, and both placements already shorten trees on rock | measured heights stay, rock counts once |
| Broken snags | the swarm branch stores the height the renderers cut; b2 and b3 predate that | one helper for both placements |
| Crowns cut flat | the trace looks one cell to each side; radius plus lean could go past it (reviewer 3) | reach and lean together at most 4 m, as before |
| One switch name, two layers | `STW_CROWN_LIGHT` is also the broadleaf light table's | `STW_CROWN_NEIGHBOURS=1`, `STW_GROUPS=1` (or 2) |

One fault is b2's own and stays open. **Without lidar its groups spend about a third of the cover
they are asked for**: 0.019 of 0.05, 0.053 of 0.15, 0.090 of 0.30, 0.146 of 0.45 (cf3b13ac7, crown
area above 3 m, 256 x 256 cells on rock). Its test `groups_carry_the_measured_cover` says so and is
marked ignored here. The map holds one tree per 20 m2 cell, and at 0.30 asked 57,229 of 65,536 cells
are already taken by trees 6 to 7 m tall. More groups cannot help: it takes taller or wider crowns,
or two trees in a cell. b2's critic saw half the photo's density at vv014. Shaping keeps what was
placed: 0.019, 0.054, 0.089, 0.136.

## Do near trees get the same crown?

Not in b3, and not quite in what landed either.

- b3 only chose one of three near archetypes by mean width. One-sided crowns, lifted bases, lost
  tops and leans were in the far form alone and would have changed at 300 to 420 m.
- Landed: an archetype is scaled by height only, so its width grows with h where the map's grows
  with h^0.49 to h^0.59. Near crowns are 0.83 to 1.28 times as wide as the map's same tree (all
  species and variants, measured in `archetypes_alone_miss_the_maps_width`).

On this branch, with STW_CROWN_NEIGHBOURS=1, both forms read one envelope (`shaders/crown_form.slang`), and the near vertex stages
move the archetype's boughs onto it. The crown's word and radius travel in a new field of the
extra-tree contract (`ExtTree::form`). conifer-near-b2 includes `shoots.slang`, so it needs one more
vertex input (`[[vk::location(10)]] uint2 form`) and one call to `fit_shoot`.

Not equal yet: the unevenness of the base by bough (13 % of the height, far form only), a crown
thinned by its own deeper shade (the far form's density is matched by leaving out shoots, not by
measured cover), and the near trees' stored optical depths, which stay those of the archetype.

## What a combined version keeps

1. conifer-a's map, format and trace; conifer-b's coverage past the map.
2. b3's shaping, once its cost is known. It is judged and wins on either placement.
3. b2's groups behind their switch until a pair with the repaired clefts wins.
4. conifer-near's or near-b2's foliage, fitted to the map's crown. The two are rivals only for the foliage.

aspen-b2 also writes its map origin into `F.hand.w`, which is the switch for shaped crowns here and in b3
(reviewer 3): one of them must move before both land.

Open for whoever goes on: aspen-b2 puts aspens into the same map (species 5 to 7). Shaping counts any
species past the conifers as a dead tree that shades little, and groups do not know that a cell is taken.

## Broadleaf, briefly

| Pair | First lane | Rival | Verdicts | Fit |
|---|---|---|---|---|
| valley-trees / -b2 | leaf optics, bark, far shadow, redraw rules, crowns from masses | crowns grown from the lit shell inwards: every branch order present, no floating leaf (ADR 0179) | b2 new in 4 of 4, all clearly | b2 already contains the first lane and falls back to its crowns for species it has no form for. Take b2's `light.rs` as the crown, keep everything else |
| aspen / -b2 | instanced stems to 3 km, clones, stand model, floor | past 140 to 210 m a grove is traced in the conifers' tree map (ADR 0189) | none for b2; the first lane's far form won 3 of 3 against no aspens | same stems and clones by construction. b2's gain is cost, the first lane's near form stays. It meets this branch in `map.rs`, `near.rs` and `spires.slang` |
