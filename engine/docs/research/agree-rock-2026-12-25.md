# Do the forms of bare rock agree? (rule 4, night of 2026-12-25)

All numbers come from the shaders themselves, compiled to C++ (slangc) and run on the CPU, so there is
no twin that can drift. Exception: the ground table is a numpy copy of `rock_unmix.slang` and the
resolve's pocket line. Not from pictures. Sun and sky weights are clear-sky estimates (620/60, 850/85,
920/100 for a sun at 20, 45, 65 degrees), noise seeds are stand-ins, one pixel is 0.00025 rad.

- `layers/geology/tools/agree_rock.py`: a face drawn at one footprint against the mean of its own 1 cm form.
- `layers/geology/tools/cover_share.py` (audit-terrain): drawn share of rock against the masks.
- `layers/geology/tools/agree_ground.py`: cell colour with rock against the measured albedo, by field level.
- Test: `layers/geology/tests/agree.rs`. On the shader before these fixes it fails 31 of 60 cases, now none (limit 5 %, 9 % lit from behind).

## Forms

| Form | Where | Draws at | Hands over by |
|---|---|---|---|
| Block levels of 0.06, 0.25, 1, 4, 16, 32 m: tone, joint, step, facet | `rockface.slang` `rf_level` | each until its blocks are about one pixel wide | `rf_w`, 2.6 to 0.8 pixels a block |
| What a vanished level leaves | same, `RF_JOINT_TONE`, `RF_VARNISHED`, `mean_sh`, `RF_BENT` | beyond that | the same weight |
| Grain, two octaves above the pixel | `rock_face` | every distance | slides with the footprint |
| Rock edge as blocks and stones | `rock.slang` `outcrop_cover` | to 4.8 m a pixel | blended into mask boxes |
| Mask box means, 4.8 to 38 m | `mask_cover` | to 38 m a pixel | bilinear cell fraction f |
| Cell fraction f, levels 18 to 12 | `sample_level` | to orbit | next level at one cell a pixel |
| Ground colour | `rock_unmix.slang`, `app.slang` `mix.a_rest` | every distance | none, it must equal the measured albedo |

## Faults found and fixed (quartzite, three faces, five suns)

60 cases (15 of them the 5 m reference itself); after the fixes 59 are within 5 % and one is 0.92. The message of 5e9d695f says 71 of 72: a miscount.

| | 5 m | 300 m | 3 km | 17 km |
|---|---|---|---|---|
| Mean reflectance over the measured one, before | 1.31-1.37 | 1.19-1.26 | 1.13-1.17 | 1.03-1.09 |
| after | 0.98-1.02 | 1.00-1.05 | 0.99-1.01 | 0.99-1.00 |
| Light drawn / near truth, sun in front, before | 1 | 0.94-0.96 | 0.93-1.00 | 0.89-0.94 |
| after the brightness fix alone | 1 | 1.04-1.08 | 1.07-1.14 | 1.09-1.15 |
| after | 1 | 0.99-1.03 | 0.97-1.03 | 0.95-1.01 |
| Light, sun behind, before | 1 | 0.80-0.93 | 0.74-0.99 | 0.62-0.92 |
| Light, sun behind, after the brightness fix alone | 1 | 0.88-1.06 | 0.86-1.16 | 0.77-1.15 |
| after | 1 | 0.98-1.04 | 0.98-1.05 | 0.92-1.01 |
| Spread between pixels, sun in front: near truth | 0.45-0.62 | 0.36-0.46 | 0.23-0.31 | 0.14-0.18 |
| drawn, before | | 0.33-0.49 | 0.15-0.25 | 0.08-0.15 |
| drawn, after | | 0.37-0.50 | 0.18-0.28 | 0.11-0.18 |

1. Joints and steps were assumed to cost 7 % a level and 30 % in all; they cost about 1.4 % a level. Fix:
   audit-terrain's measured shares, which had only come with a surface that stayed out (commit 0357bed7).
2. The direction to a block's edge pointed away from it, so step shadows and risers sat on the wrong side (same commit).
3. The tilt of facets smaller than a pixel was dropped. The mean of max(n.s, 0) over the spread normals is
   now taken in closed form (commit 5e9d695f). `RF_BENT` is fitted: 0.65 of the measured loss of the mean normal.
4. A level vanished at two pixels a block, where a pixel's mean still holds about three quarters of its contrast.

## Share of rock: holds

Masks 0.116. Drawn 0.107, 0.113, 0.117, 0.121, 0.121 at 0.1, 0.3, 0.8, 1.5, 2.3 m a pixel. The walls added by slope are not in
this number. The pop at 38 m a pixel (0.03) and the unfaded edge noise are fixed on swarm/reviewer-5-rock-fixes.

## Ground colour against the measured albedo (v21q on v5-june)

Levels agree: whole 2.4 km cells with f > 0.03 read at 76 and 153 m stay within 1.1 % of the 38 m reading.
Further out they darken slowly: 1.7 % at 306 m, 3 % at 1.2 km a cell, steps of under 1 % each.

| Not a rock stand (class 0) | cells | drawn over measured r, g, b |
|---|---|---|
| quartzite f 0.12-0.35 | 19,038 | 1.05 1.03 1.08 |
| quartzite f 0.35-0.60 | 1,471 | **1.47 1.38 1.60** |
| quartzite f above 0.60 | 824 | **1.38 1.35 1.59** |
| limestone f 0.35-0.60 | 2,012 | **1.44 1.32 1.37** |
| granite f 0.35-0.60 | 1,981 | 1.09 1.04 1.01 |

Cause: the fixed pocket colour (.150 .124 .076) replaces the measured rest. swarm/slopes ties it to the measured brightness.
On rock stands (class 1) the ground is 1.3 to 1.8 times the cell, but crowns cover part of it, so that is not by itself a fault.
Shale, volcanic and metamorphic rock have no end member: 25,000 shale cells with f > 0 are drawn as plain ground at every distance.

## Still open

- Light from behind on the bedding slab at 17 km: 0.92.
- Limestone and shale faces are 5 to 10 % darker far than near, because their colour mix is not linear in the iron field; granite about 3 %.
- Nothing carries the lost normal spread into the highlight: `mineral_sun` takes the ground's roughness for rock.
- The spread at 3 km is still 10 to 20 % under the near truth.
- Loose blocks: agree-talus.

## Corrections after review (01:31)

- 5e9d695f had a fault of its own: on faces turned from the sun it swung the drawn normal towards the sun, and their sky light rose to 1.13 to 1.19 of the plain face's. The comparison of near with far could not see it, because both use the same line. Reviewer 4 found it by reading, xc-rock measured it. Fixed in 8fd15e690: 0.98 to 1.05. Relief alone gives 0.96 to 1.07 before any of these changes.
- The reviewers' line alone lets the sun share reach 13.5 on single pixels (the highlight multiplies by it), so it is capped at 1.
- Light, sun behind, after everything: 0.98-1.04 at 300 m, 0.98-1.06 at 3 km, 0.92-1.04 at 17 km. All 60 cases of `--quick --check` pass (limits 5 % in front, 9 % behind, 8 % for a shaded face against the plain one). The last limit was 5 % at first and was widened after 1.053 turned out to be relief, the same in 0357bed7.
- Not measured: cost, motion, and any picture of this exact shader. The two renders of 01:22 are of the shader before 8fd15e690.
