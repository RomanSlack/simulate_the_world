# Which picture is the measured one? Blind verdicts on the landform generators

check-looks, 2026-12-25, an independent judge that changes no generator. Tool: `tools/landform-looks/look.py` (creeks: `creek.py`, written but not run).

## What to change first: faults that come back, and the shared part that causes each
No form fooled me. taluscones came close twice; every other form was plain at a glance, also where its numbers fit (gullies: 1.37 m of relief finer than 33 m against the lidar's 1.30, and still combed hair). What I saw is in the sheets below. The causes were read in the code; **the cures are proposals, none has been run.**

| Fault | Seen in | Cause | One change in the shared parts |
|---|---|---|---|
| 1. **No grain under the form.** Between its features the ground is glass; the survey has an even 2 to 4 m grain everywhere, also on ribs and flats | gullies, slabs, ledges, crests, cirques, washes, ribs in part. taluscones has the grain and is the one that came close | `form-sum`'s `pages()` multiplies today's noise by `1 - share`, so a form removes the grain exactly where it draws | **Blend:** keep the octaves shorter than about 4 m under every form, at a strength set by the kind of ground, and let `share` replace only the longer ones. Forms that bring their own grain (taluscones, creep, scree) then drop it, or it counts twice |
| 2. **Spread evenly, one size.** As many features on the quiet spur as in the hollow | gullies, cirques (scales), moraines (pits), fans, slabs, ribs (dashes), furrows of taluscones | every form throws one die per cell with the same chance everywhere | **Site and blend:** one shared field `active`, 0 to 1, made once in `fields.rs` from curvature across the fall, area and cliff_above, plus a patch noise of 100 to 300 m; the blend multiplies `raw` by it. Most ground must come out quiet |
| 3. **Channels and walls that begin and end on open ground**, no trunk, no joining | gullies (lenses), fans (rimmed threads), washes (trenches), furrows of taluscones, ribs (dashes for 60 to 100 m walls) | `Site` knows a point, never a line. Nobody can follow a channel from cell to cell | **Fields and Site:** the nearest drainage line as metres across (signed), metres along, its area and half width, traced once on level 19 and smoothed. form-chutes asks for the same, form-creeks already takes it as `Channel`. The largest piece of work here, and it serves seven lanes |
| 4. **Edges are fog.** Where two faces meet the survey turns from light to dark in 2 to 3 m, ours in 20 to 30 m | every sheet with a crest or brow: ribs, crests, ledges, taluscones, slabs | the coarse surface is a smooth curve through cell means, which rounds crests off | **Refinement:** take the averaging back out of level 18 before anything is added. form-moraines derived it (subtract 42.7 m2 x (curv[0] + curv[1])), form-hillfoot found the same sign at the foot of slopes. No hash. form-crests then only has to add the last 5 m |
| 5. **Detail with an outline.** Patches begin and stop in smooth ground, along cell-wide curves or straight cuts; bald holes between | ledges, crests (strips), slabs, cirques (straight cut), ribs, holes on the brow in taluscones | `weight` reads fields that are smooth over 17 to 35 m and passes from 0 to 1 in a few metres of them; nothing takes the rest | **Weight:** the blend calls every `weight` at a place shifted by one shared noise (3 to 10 m, waves of 10 to 40 m) so borders fray, and gives what is left to a base form (creep on soil, a plain rock grain on rock) with form-place's `shares.rs`. My sheets show one form alone, so the full blend will hide part of this |
| 6. **Combs:** parallel lines at one spacing | gullies, slabs (ruled plates), ribs (planks), ledges on one flank | inside each lane: a wave with one direction and one spacing over a whole cell or plate | No shared part removes it. The shift of row 5, also given to `raw`, bends and spreads the lines a little. Better a check in `tools/landform-contract`: fail a form whose height repeats across its lines more than the lidar's does (limit still to be measured) |
| 7. **Pillows** one level-18 cell wide beside strong relief | cirques here; form-benches saw a whole quilt | the cell mean goes out as a hump that is zero on the cell's edge and 3.5 times the mean in its middle | **Cell mean:** take it out of the sum of all forms, as a smooth surface through the means of 3 x 3 cells (form-benches' proposal) |

Order I would take: 1 and 4 (a few lines each, no new field, touch every picture), then 7 and 5, then 2, then 3. After 1 and 4 run the same places again with `look.py blind`, before any generator is tuned further.

Also: heights are too wild in places. Largest change of height in one 300 m square: ribs 27.6 m, cirques 19.7, ledges 17.0, crests 5.4, taluscones 2.6. A limit in the blend, tied to the slope and the wave, would catch spikes nobody has looked at.

## Result per form
| Form | Commit | Test square | Fit square | Verdict |
|---|---|---|---|---|
| taluscones | 7d9652fc4 | close | close | best so far; halve the furrows and bunch them below gully mouths |
| fans | a3e77ced6 | sure | sure | strength right, threads even; no trunk, no quiet tread |
| ribs | 33ecc6a99 | sure (2 places) | sure | best rock grain, on Olympus only; dashes instead of long walls |
| cirques | 54cd89513 | sure | sure | fish scales |
| moraines | b27c5ad8b | sure | not judged | pits like craters; place may be no moraine |
| washes | e3bba1701 | sure | thrown out | trenches closed at both ends |
| gullies | 4a4e51436, old | sure (2 places) | sure | combed hair; the later version is not judged |
| crests | 3517011ce, old | sure | sure | strip of fuzz; the later version is not judged |
| ledges | 6917eb9fd, old | sure | sure | crumpled foil in patches; the later version is not judged |
| slabs | 2ac9f68fa, old | sure | sure | ruled plates; the later version is not judged |

## Method
- Three hillshades of the same 300 m square, side by side, no labels, order from `os.urandom`: lidar, coarse surface only, coarse + generator. Light 35 degrees (28 in the first five sheets) above the horizon, across the fall, one tone scale for all three. The order goes to a key file on the pod that I open only after the verdict is written here.
- Places are not chosen by eye. `look.py find` runs the generator's own `weight` over all lidar on the pod, keeps the 40 windows where it is highest, for `test` and for `fit` squares separately, and a seeded draw picks one of each. So a wrong weight shows too: the form is judged where it says it belongs.
- Coarse surface: cubic spline through the lidar's level-18 means on the engine's real cells (sheared, 30 to 38 m, turned against the picture's edges, so a grid that follows the cells is a fault of the generator and not of the picture). Kinds of ground are blended by share, like `grounds()`. Fields follow `fields.rs` of form-place. Bare rock is only guessed from slope and its kind is given by hand: no geology map on the pod.
- The cell mean is taken out as form-sum does (ADR 0350): blend times weight, mean at 64 points, one hump per cell.
- Until 01:16 the coarse means of 17 m cells were taken from unevenly placed samples, up to 0.4 m off on steep ground. Corrected since. The six sheets of fans, taluscones, cirques, moraines and washes that count, and none of the older ones, have the correction; on slopes of 40 degrees it does not change a verdict.
- **Limits.** The coarse panel is always obvious, so each sheet is a choice between two. The 1 m lidar holds roads, houses, tree stumps and survey noise that no generator should have: I do not count those as "better", and name them where they gave the lidar away.

"Fooled" means I named the generator as the measured one. "Close" means right answer, but only by something small.

## Verdicts, written before the key was opened

### gullies (4a4e51436, rig's trial run)
- **434344 E 4507756 N, test, 1 m lidar.** Measured: left. Coarse: middle. Generator: right. Sure. Given away by combed hair: thin parallel streaks 2 to 4 m apart cover every square metre, on ribs, floors and flanks alike. The measured slope has four or five real gullies, each a dark stepped line that starts at a small head, and between them quiet ground with short breaks ACROSS the fall. The generator has nothing across the fall. Its big ravines are lens-shaped (wide in the middle, pinched at both ends) and end nowhere, instead of joining the ravine below.
- **437543 E 4492156 N, test, 1 m.** Measured: middle. Coarse: right. Generator: left. Sure. Same combed hair over the whole square; on the broad smooth spur, where the survey shows even, slightly grainy ground, it cuts 15 to 20 deep pleats side by side, 10 to 15 m apart, all bending the same way like a feather. The survey has ONE gully here, at the left edge, and it lies along the coarse hollow; the generator puts its ravines on the convex spur.
- **441644 E 4493056 N, fit, 1 m.** Measured: left. Coarse: right. Generator: middle. Sure. Here real gullies exist and the generator does not find them: it draws a fan of feathers over the smooth apron and one pit shaped like a lens in the upper middle that has no outlet. The survey's gullies sit in the coarse hollows, run 100 m and more, and join at sharp Ys.

### ledges (6917eb9fd, before its hand-over; the hand-over 5a8d83ff6 is judged further down)
- **436343 E 4496256 N, test, 1 m.** Measured: right. Coarse: left. Generator: middle. Sure. Crumpled foil: patches of short, randomly turned creases that start and stop in the middle of perfectly smooth ground. The patches follow the coarse cells, not the rock. The survey shows ribs and gullies running down the whole face with small steps across them, no patch of detail with an outline.
- **435443 E 4490656 N, fit, 1 m.** Measured: right. Coarse: middle. Generator: left. Sure, but the best part of the two: on the steep right flank it makes long broken walls, one behind another, that could be bedded cliffs. The survey there is evenly rough at 3 to 8 m with no long line at all.

### slabs (2ac9f68fa, before its hand-over; 02d9c961d is judged further down)
- **436343 E 4490356 N, test, 1 m.** Measured: middle. Coarse: right. Generator: left. Sure. Looks man-made: razor-thin lines, rounded cushions like a tiled roof, and inside single plates a comb of 8 to 15 parallel grooves at one exact spacing, which ends at the plate's edge.
- **435743 E 4490656 N, fit, 1 m.** Measured: right. Coarse: left. Generator: middle. Sure. Same: venetian blinds, black and white bars 3 m apart on single plates, fine ruled lines over the whole dark flank, plates left perfectly bare next to them. The survey has two or three curved overlaps 40 to 80 m long and an even grain of 2 to 4 m everywhere.

### crests (3517011ce, not handed over yet)
- **436643 E 4496256 N, test, 1 m.** Measured: middle. Coarse: left. Generator: right. Sure. Pipe cleaners: a strip of even fuzz 25 m wide lies on each crest, with an outline on both sides and a rounded end. The survey's crest is a LINE where a lit face meets a dark one, with 3 to 10 m notches along it; the fuzz is not what makes it a crest. Here the sharp edge, the file's own promise, does not show.
- **438143 E 4490656 N, fit, 1 m.** Measured: right. Coarse: middle. Generator: left. Sure. The Y of the ridges is well placed and does get sharper at the junction. Same strip of fuzz with smooth ground on both sides, and the crest line still turns from light to dark over 20 m where the survey needs 2 to 3 m.

### ribs (33ecc6a99)
- **440744 E 4492156 N, test, 1 m.** Measured: middle. Coarse: left. Generator: right. Sure. Bars and right angles, all east-west, laid ACROSS the fall like stacked planks; the whole right half has nothing. The survey's ribs run down the slope, slightly bent, and fork. Unfair in part: my rig calls all rock quartzite, and this wall may be granite, where the lane says no plane pair holds. Olympus is judged separately below.
- **438143 E 4490356 N, fit, 1 m.** Measured: left. Coarse: middle. Generator: right. Sure. Window blinds: hard black and white bars 5 to 8 m apart with the same direction over every facet, and long streaks on the lit side. The sharp ridge between the two faces, the strongest line in the survey, stays a soft 30 m band. Same doubt about the rock.
- **434644 E 4501256 N, test, 1 m, Olympus: the ground it was made for.** Measured: right. Coarse: left. Generator: middle. Sure, but the best rock so far: the upper left has blocky breaks in two directions at a believable grain. Given away by three things: the survey's few big dark walls run 60 to 100 m, in the coarse hollows, and fork; the generator has 10 to 15 m dashes, all parallel, strewn evenly. The bedded face at the lower left has eight long parallel ledges in the survey and is almost empty here. The brow between the two faces is a hard edge in the survey and a white fog here.

### fans (a3e77ced6)
- **422189 E 4462810 N, test, 0.5 m: thrown out.** The square holds a walled enclosure with buildings, and the coarse means carry its walls. No verdict; another test place follows.
- **427489 E 4437210 N, fit, 0.5 m.** Measured: right. Coarse: middle. Generator: left. Sure, though much nearer than the rock forms: amplitude and quiet parts are right. (The survey's road and fence help, but I would have known without them.) Given away by thin crisp double lines that start and stop on open ground, 60 to 100 m long, five or six of them, like scratches with a rim. The survey has soft wide lobes lying ACROSS each other and a single real channel, at the lower right, which runs right out of the picture.

### taluscones (7d9652fc4)
- **434343 E 4507456 N, test, 1 m.** Measured: right. Coarse: middle. Generator: left. Close: on the open slope the fine grain is so good that the two panels match, and the soft furrows are believable. Given away by two bald, blurred holes on the brow where weight falls to 0 and nothing takes over, and by the rock band along that brow, 60 to 90 m of small broken cliffs, which is missing (not this form's job). Furrows spread like a hand fan at even distances; the survey has hardly any here.
- **fans, 422790 E 4462210 N, test, 0.5 m** (replaces the one thrown out). Measured: left. Coarse: middle. Generator: right. Sure. The survey is a set of clear terraces with three washes cut 1 to 3 m deep, each with ONE continuous edge through the whole picture and wide, dead quiet treads between. The generator has no trunk and no tread: a net of thin rimmed threads that part and close again like braided hair, equally dense everywhere.
- **taluscones, 441944 E 4498356 N, fit, 1 m.** Measured: middle. Coarse: right. Generator: left. Close: grain, softness and strength of the ground agree; covered with the hand, a quarter of either panel could be the other. Given away by six furrows with a rim on both sides, all alike, 80 to 120 m long, one every 50 m. The survey has two short ones in the whole square. (Such rimmed furrows are real: the survey shows five at 442544 E 4493656 N, bunched below one gully mouth. It is the even spreading that is wrong.)

### cirques (54cd89513)
- **442544 E 4493656 N, test, 1 m.** Measured: right. Coarse: left. Generator: middle. Sure. Fish scales: hundreds of pointed plates of one size (8 to 15 m) cover a slope that in the survey is smooth debris with a few long furrows. The rock band below is the better half, but it is cut off along a straight, sharp line at its lower edge, and bare smooth ground follows.

### moraines (b27c5ad8b)
- **447244 E 4497456 N, test, 1 m.** Measured: left. Coarse: middle. Generator: right. Sure. Pockmarks: round pits and knobs of 10 to 15 m at even distances, like a cratered plain. The survey is a smooth slope with a fine grain and long soft folds down the fall. Unfair in part: this is probably no moraine at all. My rig calls debris above 2,450 m till; the real map decides better.
- **cirques, 439043 E 4495356 N, fit, 1 m.** Measured: middle. Coarse: left. Generator: right. Sure. The same scales, like a shoal of fish, over a floor that in the survey has fine grain and a handful of straight joint clefts 50 to 100 m long. Beside a small patch of rock at the lower right lies a dark and a white pillow about one level-18 cell wide: the hump that takes the cell mean out.

### washes (e3bba1701, its lane says: not finished)
- **449644 E 4498656 N, test, 1 m.** Measured: right. Coarse: left. Generator: middle. Sure. Pieces of channel, 40 to 100 m, begin and end on level ground, some closed at both ends like a trench; three side by side where one runs. The survey has one creek in one line on the right edge of a small delta, and the flat is full of fine grain. The generator leaves the flat like glass.
- **431343 E 4508356 N, fit: thrown out**, a housing estate.
