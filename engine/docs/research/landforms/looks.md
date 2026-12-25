# Which picture is the measured one? Blind verdicts on the landform generators

check-looks, 2026-12-25, an independent judge that changes no generator. Tool: `tools/landform-looks/look.py` (creeks: `creek.py`).

## Method
- Three hillshades of the same 300 m square, side by side, no labels, order from `os.urandom`: lidar, coarse surface only, coarse + generator. Light 35 degrees (28 in the first five sheets) above the horizon, across the fall, one tone scale for all three. The order goes to a key file on the pod that I open only after the verdict is written here.
- Places are not chosen by eye. `look.py find` runs the generator's own `weight` over all lidar on the pod, keeps the 40 windows where it is highest, for `test` and for `fit` squares separately, and a seeded draw picks one of each. So a wrong weight shows too: the form is judged where it says it belongs.
- Coarse surface: cubic spline through the lidar's level-18 means on the engine's real cells (sheared, 30 to 38 m, turned against the picture's edges, so a grid that follows the cells is a fault of the generator and not of the picture). Kinds of ground are blended by share, like `grounds()`. Fields follow `fields.rs` of form-place. Bare rock is only guessed from slope and its kind is given by hand: no geology map on the pod.
- The cell mean is taken out as form-sum does (ADR 0350): blend times weight, mean at 64 points, one hump per cell.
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
