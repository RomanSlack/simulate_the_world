# Motion set

Does the world hold together while the camera moves? Six short headless flights, each measured against itself, so a pop,
a late shadow or a hole shows up as a number and a contact sheet. Runs on the pod:

```sh
STW_REMOTE_WT=/root/wt tools/remote env CARGO_TARGET_DIR=... bench/motion/run.sh OUT_DIR [clip ...] [-- extra stw flags]
python3 bench/motion/measure.py --table OUT_DIR [OUT_DIR_BEFORE]
```

| Clip | Camera |
|---|---|
| `dive` | the Dive from 20 km to 2 m (path frames 2200 to 4278, step 6) |
| `approach` | `olympus.path.toml` 30 to 37 s: over the foothills to the west face |
| `valley` | `olympus.path.toml` 6 to 12 s: the valley floor to Millcreek |
| `ridge` | over the Olympus crest at 60 m/s, about 45 m above the ground |
| `walk` | owner pose: jog, turn 180 degrees in 0.75 s, twice |
| `strafe` | owner pose: sideways at 2 m/s past grass, shrubs and cottonwoods |
| `cshadow` | `olympus` 30.8 to 35 s: its third cloud shadow map publish lands on frame 3468, the worst one measured (A/B loops) |

The camera is a pure function of the frame, so two builds see the same views. `STW_MOTION_DUMP=PREFIX` makes stw write each
frame's luma, half-resolution depth and camera. `measure.py` moves every pixel of a frame into the frame before with its own
depth and both cameras, then reports per distance band: `shimmer` (mean luma change that motion does not explain), `pop`
(share of pixels more than 12 levels outside what the previous frame showed around that point), `geo` (share whose depth
the previous frame did not have). `step` counts tiles whose mean brightness jumps in one frame, which `pop` misses when the
jump is broad and small. Events are 40 px tiles that change far more in one frame than in the frames around it;
`<clip>-events.jpg` shows each one two frames before to two frames after. `settled` compares the moving frame with the
same camera held for 48 frames: `late` / its p99 (8 x 8 block means, luma levels) / `sharp` (gradient ratio, 1 = as sharp).

Limits: grass and leaves in wind have no motion vectors, so their sway counts as shimmer; fast close leaves count as `geo`
(real disocclusion). Headless placement waits for its worker, so late trees in a live flight do not show here. The pod is
shared: no timing claims. `make_paths.py` and `probe.sh` rebuild the paths when the terrain pages change.

## Rest per layer

`layers.sh OUT [clip:run ...]` plays slow 60 frame flights (`owner`, `olympus`, `meadow`) whole and once without each layer; `rest.py OUT clip` reports what
changes from frame to frame outside the 3 x 3 range of the frame before (moved with depth and both cameras), per distance and on each layer's own pixels;
`pairs.py` cuts consecutive frames at 100 % for the critic. Needs an stw patched with `bench/flight/patch.py` of `swarm/flight`. Two runs of one build agree to 0.001.
Limits: a slow drift inside the 3 x 3 range is not seen; the runs are in calm air, so never compare them pixel by pixel with `windy`. Keep the path clear of
trees: a first meadow path flew through a conifer and scored 20 times too high.
