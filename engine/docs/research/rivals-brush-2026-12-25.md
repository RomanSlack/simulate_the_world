# Brush and slope cover: what each rival solves, and one field for all (port-brush, 2026-12-25)

**Answer.** Yes, one field can say where a thicket ends for every form, and it is on this branch behind `STW_SHRUBS_FIELD=1`: `layers/shrubs/shaders/thicket.slang`, twin `src/thicket.rs`. It is neither rival's pattern alone. The cell's cover and two coarse octaves of the first lane's noise decide where brush grows, clone cells after shrubs-b2 decide where it ends. Near crowns, crown walk, far mean and cast shadow all read it. Nobody has seen a picture of it yet.

Code read: shrubs 74892b65, shrubs-b2 65cfa398, shrubs-b3 9fb131c8, slopes 0cc05d3f, slopes-b2 f072edd5, hold-shrubs b6d680ac, agree-oak 067600b9, cover-pattern.md 591f266e.

## Who solves what

| Part | Best source | Why | State |
|---|---|---|---|
| Leaves and stems to 250 m | shrubs-b3 (ADR 0180) | the only form with stems, gaps and an outline against the sky | no blind verdict; reviewer 3 found a possible bare ring at 290 m (65,536 crowns kept of up to 175,000) |
| Middle distance, single crowns | shrubs (lobed crown walk) | blind win over plain spheroids at vv014's foot (log a1) | in work; light against the sun is too dark (agree-oak: leaves 2.5 to 3.2 times brighter) |
| Middle and far shape | shrubs-b2 (domes of ADR 0167) | a clone keeps a lit and a shaded side when its crowns are under a pixel; the walk goes flat there and leans on noise mounds | no blind verdict; costly by reading (reviewer 3) |
| Far light | shrubs-b2 (four light shares from its own traced crowns) | its own test holds the far mean within 5% of the traced crowns | needs a new table whenever a crown shape changes, so it does not fit the walk's lobes or b3's clumps as it stands |
| How much brush a cell holds | shrubs (lidar shares, `ZONE_CLOSE`) | scout: 0.67 with trees against 0.68 in the image | same in all three |
| Where a thicket ends | **this branch** | table below | off by default |
| Brush in soil pockets of rock cells | shrubs (pockets, log a2: blind new, clearly) | slopes-b2 solves the same collar from soil depth | two fixes for one fault: keep one |
| What fills the openings | slopes for the look (blind wins at vv014, olympus-air and near, on a different base), slopes-b2 for the cause (soil depth, wetness) | slopes-b2 has no blind verdict | see "Slopes" |

**What the rivals already share:** the cell's cover `occ_mean`, the terrain shift `tshift`, the crown lattice's seed, and `NearPlacement::place`. b3 draws exactly what `place` returns, so it follows any change of the pattern without a line of its own.

**What clashes on a merge:** `limits.w` of the uniform block means switch bits in shrubs, "clones on" in b2 and the fade distance in b3. `rock.z` is plant-shadows-b2's. This branch uses `rock.w`, which no other lane uses.

## The pattern, measured

`layers/shrubs/tools/thicket_field.cpp` places the same 2 m crowns by each rule on a 25 degree slope of 512 m and compares the rule's far form with the box mean of its own crowns. It is a port of the rules with its own hashes and one seed, not the shader. Canopy share asked: 0.50.

| Rule | Correlation of far and near at 2 / 4 / 8 / 16 m a pixel | rms at 8 m |
|---|---|---|
| Noise, now (exponent 0, edge 0.35) | .74 / .76 / .75 / .62 | .20 |
| Noise, scout's grain (0.2, 0.15) | .84 / .85 / .82 / .69 | .21 |
| shrubs-b2, 24 m clones, own hashes only | .92 / .94 / .93 / .86 | .15 |
| **Clones 12 m under 32 and 64 m noise (this branch)** | **.88 / .95 / .96 / .69** | **.12** |

The real shader and the real `place`, run on the CPU by hold-shrubs' contract tests (`tools/field_test.sh`, first version of the field, 106c228e9 with its two typing repairs; the present one differs only in how it fades with distance and has not been compiled in the crate, no build slot came free):

| Test | Noise, now | This field |
|---|---|---|
| Far pattern against near, correlation at 2 / 8 / 16 m a pixel | .844 / .749 / .637 | **1.000 / .983 / .678** |
| Spread of cover, far against near, at 8 m | .229 of .272 | .317 of .342 |
| Spread at 16 m | .160 of .225 | .160 of .287 |
| Mean chord, thicket and opening | 4.8 and 5.5 m | 18.9 and 22.0 m |
| Drawn near cover where .258 / .422 / .669 is asked | .205 / .350 / .583 | .234 / .365 / .569 |
| Far patches where .281 / .459 / .727 is expected, 5 m a pixel | .306 / .471 / .716 | .326 / .478 / .712 |
| Same crowns far and near: worst error on a slope, on knolls | .056, .027 | .045, .048 |

So at 16 m a pixel and beyond the field is no better than the noise: both have faded most of the pattern out. Knolls got worse (.027 to .048), the reason is not known.

That first version missed its share by up to 0.053 at 10 m a pixel (0.847 for 0.90). The present one sends what the footprint blurs to the expected share. In the C++ port it stays within 0.024 at 0 to 20 m a pixel for shares of 0.1 to 0.9, and membership moves by at most 0.0003 over 0.5 mm, so leaving out clones beyond the 27 cells makes no seam that shows. Bounding the two distances to make that exact was tried in the port and dropped: it draws 0.172 where 0.10 is asked, and a stretched bound tears.

- shrubs-b2's rule agrees best with itself, but in this port it draws **0.08, 0.31, 0.56, 0.81** of the ground when asked for 0.30, 0.50, 0.70, 0.85. Its `GROW` table looks stale. b2 should run its own test `clones_hold_their_share`; I did not run it.
- Clone size: a 12 m lattice cut by the ground gives pieces of about 100 m2. Measured clones are 110 m2 (Chalmers and Nadkarni 2015). A 24 m lattice gives about 395 m2.
- Openings at 0.70 cover, size that half the open area lies above: this branch 613 m2, 90% point 3,301. Measured where cover is 55 to 85%: 593 (Olympus) and 919 (Red Butte), 90% points 7,905 and 9,049. Noise now 247 and 1,252, scout's grain 644 and 2,536. So the median fits and the largest openings are too small in every rule.
- Patches at 0.30 cover come out larger than measured with every rule (1,111 m2 here, 171 to 271 measured at 15 to 45%). Not solved.
- Two clones that both live close without a lane between them. b2's lanes would open a closed canopy (oak clones are 97.7% covered inside).

## One field, five readers

| Distance | Form | Reads |
|---|---|---|
| to 250 m, gone at 400 | b3's clumps (or leaves to 160 m) | `place` at a crown's own base |
| to about 1.8 km | crown walk | `patch_at` at the same base (hold-shrubs' fix) |
| same, or instead of it | b2's domes | would replace `clones_near` and `clone_margin`: its height profile needs the depth in metres, `x * EDGE_M`, which ends at 4 m; not written |
| to 17 km | far mean, light shares | the same function with the pixel's footprint: borders soften, clones fade between 8 and 24 m a pixel, then only the expected share is left |
| under and beside | slopes | see below |

## Slopes

1. `slope_cover` paints its own brush (0.042, 0.053, 0.020) from its own noise, under and between the drawn shrubs. That is a second set of thicket outlines, and shrubs reads this ground as its albedo. The pass returns a ratio to its own mean, so in the zone where shrubs draw (below 2,150 to 2,450 m) its `brush` term can go without moving the mean colour. It should keep straw, soil, stone and the low green under 1.5 m, which is what the scout found missing in shrubs (image 0.63 green where the engine has 0.43).
2. slopes-b2 moves the thickets by `1.6 * (brush share - mean)`, in the shader only. `near.rs` does not know it, so crowns change at the near handover. Fixed by handing `place` the same soil window, which exists on the CPU.
3. The scout measured that hollows move brush cover by only -0.16 to +0.06 inside a 38 m block. Concavity 1.2, aspect 2.0 and slopes-b2's soil shift all push the same way. Use one of them, small. Soil depth should decide what fills an opening, not where the thicket stands.
4. `STW_SHRUBS_CONC` changes the far form only (found by fu-brush). fu-brush owns the four grain constants; with this field on, `OCT_EXPONENT` and `EDGE_HALF_WIDTH` no longer matter and `TOPO_CONCAVITY` 0.2 still does.

## What a combined version keeps

shrubs' cover and pockets, hold-shrubs' noise at the crown's base and blended cells, this field, agree-oak's light constants, b3 near, the lobed walk in the middle. b2's domes only if a blind review prefers them to the walk at 300 m to 2 km; its four light shares are worth taking for the far mean either way, with a table traced from the crowns that are really drawn.

## Not known

- No render. Whether round clone outlines read better than noise at vv014 and at 300 m is for a looker.
- Shimmer: clones are drawn down to about one pixel each (24 m wave at 12 m a pixel, half weight), more than the two pixels of ADR 0010. The rms above says the picture is nearer the truth with them; motion was not tested.
- agree-oak's fault 3 stays: far open slopes read 0.52 to 0.81 covered, because the mean cover goes through `veg_view` as if crowns were spread evenly. Where patches are unresolved the right call is `veg_view(c_in)` weighted by the membership.
