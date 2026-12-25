# Do the forms of talus agree? (agree-talus, 2026-12-25)

Hard rule 4: finer detail agrees with coarser detail. Loose rock is drawn in several forms by distance and by place.
This page lists them, measures where they disagree and says what was changed.

**Method.** `layers/terrain-micro/tools/agree/stones.py` compiles the engine's own shaders (`talus.slang`,
`rockface.slang`, `scree.slang`) to C++ with slangc and runs them on the CPU, so there is no second copy of a formula that
could differ. `src/talus_agree.rs` (an ignored test) settles real blocks with the real generator on a 30 degree slope.
Nothing here is measured from a picture. Assumed, not taken from the engine: the ratio of sky to sun (0.10, 0.11 and 0.15 at sun
heights of 65, 45 and 20 degrees) and the sky's colour.

## The forms

Pixel angle 0.000675 rad (45 degrees over 1080 lines).

| Form | Code | Where it draws | How it ends |
|---|---|---|---|
| Solid blocks, 9 size classes, 1.8 cm to 9 m | `terrain-micro/src/talus.rs`, `talus.slang` | from 2.5 px a block (1.3 px from 0.58 m up), at most 3.5 km | shrinks into the ground between 1 and 2 times that size |
| Scree (stones too small to draw) | `scree.slang`, `scree_pass.rs` (boulders, WIP) | footprint over 0.8 to 3 cm, to the rim of its map (about 2.1 km) | fades over the last fifth of the map |
| Loose stones in the outcrop edge | `rock.slang` `outcrop_cover`, 0.1 to 0.25 m | pixels up to about 5 m, only near a rock edge | cover 0.7 x share |
| Alpine talus (above about 2,800 m) | `ecology/shaders/alpine.slang`, 2 m, 0.5 m, 0.12 m | until each size is a pixel or two | one mean colour |
| Creek stones | `apps/stw/src/blocks.rs`, `blocks.slang` | with `--rivers`, near the channel | shrink at the rim of their set |
| Creek bed cobbles | `rivers.slang` `cobble_light` | under water | grey bed |
| Lake rim | `talus.rs` `shore_cover` (view-lake) | 0.6 m under to 0.5 m over the water | same generator as talus |
| Far ground | terrain's 30 m albedo | everywhere else | none |

## Results

### 1. Colour of a block against its cliff

Mean reflectance over the measured end member of the rock (1.00 is right), sun at 45 degrees.

| | 1 cm a pixel | 10 cm | 1 m | 3 m |
|---|---|---|---|---|
| Quartzite block, before | 0.91 | 0.81 | 0.74 | 0.74 |
| Quartzite block, after | 1.02 | 1.01 | 0.98 | 0.98 |
| Cliff, before | 1.31 | 1.20 | 1.15 | 1.10 |
| Cliff, after agree-rock 0357bed7 | 1.00 | 1.02 | 0.99 | 1.00 |

Limestone and granite behave alike. After the fix, block over cliff is 0.99 to 1.03 in luminance and 0.99 to 1.01 in red
over green. The shares of fresh rock, stain, varnish and lichen in `rf_stone_mean` are fitted by the script, and they belong to the
lichen rule in `talus.slang`: when boulders thinned the lichen (0.36 to 0.12 on faces turned to the sky), blocks came out 7 to 11 %
too bright until the fit was repeated. Whoever changes `past` runs the script again.

**So the block's own material was never brighter than the cliff's.** The chalk white comes from
`rock_unmix`, which brightened a stone by up to 1.25 (found by cause-talus, being fixed by boulders), and from tops that face the sun.

### 2. The same block on ground without mapped rock

`rock.slang` treats a stone as rock only where the field under it has a rock type. On mapped loose ground the block kept a grey
written by hand in `talus.slang`. That grey over the cliff's colour, in luminance:

| | quartzite | granite | limestone |
|---|---|---|---|
| before | 1.35 | 1.82 | 2.14 |
| after | 1.00 | 0.99 | 1.00 |

Still open: such a block has no face pattern, and any block takes the rock type of the ground under it, not of its cliff.

### 3. Talus and creek stones (`--rivers`)

With `--rivers` no talus, scree or lake rim was drawn anywhere: `engine.rs` made the loose rock only when there were no creek
stones, because both shared one sun map. Cover fell from up to 0.9 to 0 by a flag. Changed so that both are drawn.

### 4. Cover and light when a size class is dropped

Being computed; see the next version.

### 5. Colours of the generators at one place

By hand from the constants, dry stones:

| | r | g | b | luminance | r/g |
|---|---|---|---|---|---|
| Talus and lake rim, quartzite | 0.236 | 0.208 | 0.152 | 0.210 | 1.14 |
| Alpine talus, far mean | 0.214 | 0.170 | 0.144 | 0.177 | 1.26 |
| Creek stones | 0.21 | 0.19 | 0.16 | 0.19 | 1.10 |

Alpine talus is about 16 % darker and 11 % redder than ADR 0112's blocks. boulders ba2e8375 gives blocks on alpine ground a colour of
their own there (0.310, 0.245, 0.205, chosen while a stone's detail still darkened it); with a detail of mean 1 it is alpine's own talus
colour before gaps, 0.268, 0.212, 0.180, so block and painted talus agree. Its colour is the measured pink quartzite; the rock
field's end member is still in satellite bands, and optics' conversion (184f93b5) moves it to 1.22, which closes most of the hue step.

## Repeat

```
STW_AGREE_OUT=/root/agree cargo test --release -p stw-terrain-micro agree_dump -- --ignored
python3 layers/terrain-micro/tools/agree/stones.py /root/agree
```
