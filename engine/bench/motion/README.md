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
| `brush` | 45 m over Gambel oak at 12 m/s: crowns pass the change from far crown to leaves (160 to 110 m) |
| `woods` | a jog between conifers (from path frame 350, before that it brushes through boughs): needles change to shoot quads at 17 to 24 m |
| `cshadow` | `olympus` 30.8 to 35 s: its third cloud shadow map publish lands on frame 3468, the worst one measured (A/B loops) |
| `smoke` | 85 frames of `approach` with one publish: does this build run at all |

After changing a shader on the pod, `touch` it before building: cargo keeps the old compiled shader when the file's time is
older than the last build (easy to hit with rsync or an A/B file swap), and `STW_SKIP_GPU=1` tests do not notice.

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
