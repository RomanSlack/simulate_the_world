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
