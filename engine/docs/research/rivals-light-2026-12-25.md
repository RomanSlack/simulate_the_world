# Light and shadow: the rival lanes side by side, and one rule for who supplies what (port-light, 2026-12-25)

Read from code: swarm branch e08097b9, merged up to 6d547165; lanes looked at again at 00:46; gi b873cc37, gi-b2 6659b568, light 818f3323, light-b2 d567d635, one-light 9f67eb88, plant-shadows 7f48062a, plant-shadows-b2 47b54afd, raytrace 1b04cbb0, foliage-light 4785e5f1, foliage-light-b2 f4ae468b, camera bb9d61c8, camera-b2 4139b62b, hour-sum (ADR 0300), agree-shadows c95aa9d5. It extends [agree-shadows' table](https://github.com/RomanSlack/simulate_the_world/blob/swarm/agree-shadows/engine/docs/research/agree-shadows-2026-12-25.md) (letters H, C, K, T, R, B, S, P, F are its). No render was made here. "Ran" means the CPU test of this branch; everything else is read or calculated and says so.

## 1. Which part of which lane solves which half

| Fault | First lane | Rival | Keep in the combined version | Blind verdicts that exist |
|---|---|---|---|---|
| Shaded slopes: light off the land | gi: `lighting.local`, a few metres, screen space | gi-b2: probes, from 15 m to many km | **Both.** They cover different distances. The old estimate (hidden sky in the receiver's own colour) goes where the probes are | gi grass: 2 new, 1 tie. gi-b2: none |
| Shaded slopes: direction of the sky | light: the evidence only (`STW_SLOPE_SKY`) | hour-sum: SH9 sky at every hour, with a lit plain under the horizon | **hour-sum's sky.** Its plain only until the probes are there (fault 2) | directional sky at Blanche: new, slight to moderate |
| Long shadows at low sun | light: horizon pages; one-light: same sun and sky for every receiver | light-b2: one march over ground and crowns to 32 km | **light-b2 for reach**, one-light's shared functions for the receivers. Pages stay below about 6 degrees and as fallback. Rings R go when the field is on | light-b2: none. one-light: water 2 new, brush 1 new, 1 tie; in one more water pair new was the less bad of two called unfit |
| Shade under near trees | plant-shadows: 2.7 cm map to 45 m, real penumbra, more casters | raytrace: rays for broadleaves nearer than 100 m | **plant-shadows as the base** (conifers, shrubs, sage, any GPU). raytrace on top for broadleaves where the card can | raytrace: 3 of 3 new, against the merged 25 cm map, not against plant-shadows' 2.7 cm map: that pair is missing. Its log: 1.28 ms for the rays on an RTX 4090, shared, and a build of 260 to 620 ms when a crown shape first comes near. plant-shadows: 7 of 7 new, but the lane withdrew its far pictures (a wrong fade in the build) |
| Shade inside far brush | plant-shadows: tried taller plants' shade on the shrub canopy, took it out again at 14f28123 (it darkened the sky's light too) | plant-shadows-b2: the shrubs' own crowns, one by one | **plant-shadows-b2** for own crowns. Shade from trees on brush stays open: it needs the direct light apart in `shrubs.surface` | plant-shadows-b2: none |
| Light inside a crown | foliage-light: fitted function of depth, all plants | foliage-light-b2: traced table, broadleaf leaves only | Undecided. **Shared by both and worth merging first: the surface's alpha with two shares** (straight sun, bounced sun). One decoder in `app.slang` | foliage-light: mixed, narrow both ways; not approved. foliage-light-b2: none |
| Picture too dark in shade | camera: new curve, opt-in | camera-b2: meter that weighs highlights | Neither supplies light. A camera must not repair a missing supplier: judge it after the light is right | camera: mixed, now opt-in. camera-b2: none |

What they share: the trees' sun map and its edge (T, R, S, rays, both foliage tables, light-b2 all fade on it), `light.sky_vis` (gi-b2, one-light, hour-sum, both foliage lanes), and the 0.6 + 0.4 n.up sky.

## 2. The rule

In `layers/lighting-gi/shaders/include/light_shares.slang`, three rules as small functions (`sun_past_plants`, `light_around`, `sun_map_share`), plus two helpers.

1. **Different things in one ray's way: multiply.** Cloud x ridge x block x plants.
2. **One thing in two systems that hand over: blend the two answers**, weights sum to 1. Never multiply two answers that were each faded to 1 first.
3. **One thing in two systems at full weight: take the darker answer.** Only conifers need it, where instance and trace overlap.
4. **Ambient light goes by direction.** Each direction from the face is open sky or land, once. For land: probes, or until they are there the two guesses (hidden sky, lit plain).
5. Shade is taken from the light it belongs to, never from a finished colour (agree-shadows fault 1).

### Sun: who supplies which occluder

w is `sun_map_share`: 1 inside the map, falling from 215 to 255 m across the sun, 304 to 361 m along it at 45 degrees, 629 to 749 m at 20.

| Occluder | Near | Then | Far | Joined by |
|---|---|---|---|---|
| Ground, ridges | near march | light-b2 field (above about 6 deg of sun) or pages | pages below about 6 deg, and past the field | light-b2's own fade (reads as a blend) |
| Cloud | map C, everywhere | | | multiply |
| Blades, twigs, stones within 3 m | contact ray K | | | multiply; overlap with T measured by one-light: at most 0.3 % of pixels change by more than 8 codes |
| Broadleaves | rays to 100 m of camera distance, or the 2.7 cm map to 45 m | 25 cm map, weight w | rings **or** field, weight 1 - w | `sun_past_plants` |
| Conifers | their instances in the map | both, 180 to 420 m | traced trees S | `sun_past_plants` (darker one) |
| Oak, sage | map, to 110 to 160 m and 60 to 90 m (plant-shadows; merged: 45 to 60 m) | own crowns in `shrubs.surface`, same ramp | same | blend, in `near.slang` |
| A leaf's own crown | map or rays, weight w | crown path or table, weight 1 - w | same | `sun_map_share` on this branch; merged: a round fade that gave the crown twice in the map's corners (agree-shadows fault 5) |
| Talus blocks | block map | none | none | multiply |

### Sun: which receiver takes it (the combined version)

| Receiver | Cloud, ridge, contact | Broadleaves | Conifers | Own crowns | Still missing |
|---|---|---|---|---|---|
| Ground, rock, snow, blocks | y | y | y | - | glints of snow read `sun_vis` alone |
| Blades | y | y | y | tuft terms, faded where K resolves them (gi) | |
| Broadleaves, near conifers | y | y (rings only in plant-shadows) | map only | crown path | conifers past the map |
| Far brush | y | nobody (plant-shadows took it out) | agree-shadows | plant-shadows-b2 or the mean | |
| Far conifers, stand | y | - | own trace | y | broadleaves |
| Water, foam, falls | y | - | - | - | all plants. light-b2 repairs the far part for free, since its field is in `light.sun_vis` |

### Ambient: who supplies which direction

| What the direction meets | Supplier | Until it is merged | Not together with |
|---|---|---|---|
| Open sky | sky lobe (hour-sum) x `sky_vis.z` | 0.6 + 0.4 n.up | |
| Leaves of the same crown or tuft | foliage-light or its rival | each plant's own terms | `lighting.local` at full strength on the same leaves (gi keeps 0.35 of it) |
| Things within a few metres | `lighting.local`: takes the ambient share down by what it hides, adds what that sends back | `root_sky`, duff, tuft terms | those same three: gi follow-up 4 is still open |
| Land from 15 m on | probes (gi-b2) | hidden sky in own colour, plus hour-sum's plain | **either of those two** |
| Land between a few metres and 15 m | nobody | | a small gap, not measured |

## 3. Faults found

**1. Merged code, and four waiting branches: tree shadows let sun through where the map ends.** The map and the rings hold the same trees. Each answer is faded to 1, then they are multiplied, so in the full shade of a tree a quarter of the sun comes through halfway. Ran, for a shadow with no light in it: 0.250 at worst, more than 0.05 from 221 to 249 m across the sun, 313 to 353 m along it at 45 degrees, 646 to 730 m at 20. The same product stands in plant-shadows (`plant_sun` x `far_plant_sun`), light-b2 until d7943e5f and raytrace (its fade x the map x the rings). In agree-shadows' new stand term it is small: conifers let at most 0.06 through under this rule, because the trace starts at 180 m.

**2. gi-b2 with hour-sum: the land lights a wall twice.** hour-sum puts a lit plain into `slope_sky`; gi-b2 multiplies `slope_sky` by the sky seen and adds the probes, which hold the same plain. Ran, with equal radiance from all sides: an open wall gets 1.5 times the light there is, an open face leaning over by 53 degrees 1.9 times. git will not flag it as a fault. gi-b2 alone has a smaller one: 0.6 + 0.4 n.up is 0.6 on a wall where the sky fills 0.5, so a tenth of the sky's light is there on top of the probes (calculated).

**3. Merged with S7 (6d547165): `resolved_sun` was stored before the rings were applied**, so `lighting.local` takes ground in far tree shade for sunlit and treats too little of its light as ambient. Only with the local pass on (off by default). Repaired on this branch in one line; read, not rendered.

## 4. The branch, and what each lane changes

`swarm/port-light`: the include, its CPU test (the shader's own text through slangc and c++), and the resolve behind `STW_SUN_RULE=1`, which repairs fault 1 for ground, rock, blades and snow. Off by default until somebody has looked at it. A second commit gives `leaves.slang` and `shoots.slang` the map's own share for their crown path (agree-shadows fault 5). That one has no switch: it changes the shaded leaves of trees 205 to 360 m from the sun's axis through the camera, brighter in the map's corners, and nothing nearer.

| Lane | One change |
|---|---|
| plant-shadows | Return the map unfaded from `plant_sun`, the rings unfaded from `far_plant_sun`, and join them with `sun_past_plants(share, map, 1, rings, 1)` |
| light-b2 | Done by the lane at d7943e5f: the sum of the two faded answers less 1, which is the same blend. Water and other readers of `sun_vis` alone keep the product |
| raytrace | Return the rays unfaded and pass them as `rays` |
| agree-shadows | Pass `1 - st.r` as `stand` instead of `sunlight *= stand_sun` |
| gi-b2, hour-sum | Split `slope_sky` into its sky and its plain, and call `light_around` once. Whoever merges second does it |
| foliage-light, foliage-light-b2 | Keep `mapped` as this branch has it in `leaves.slang` and `shoots.slang`; foliage-light changes that same line |

## 5. How this would be shown wrong

- A look at a tree row whose shadow crosses 221 to 249 m (or 646 to 730 m along a 20 degree sun), `STW_SUN_RULE` 0 against 1, that prefers the lighter gap.
- Rings that are darker than the map for the same tree: the blend then shows a step the product hid. The two are not calibrated against each other here.
