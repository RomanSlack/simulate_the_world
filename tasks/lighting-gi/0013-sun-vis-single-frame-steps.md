---
id: lighting-gi-0013
layer: lighting-gi
title: Single-frame steps in the horizon sun term with a still camera
status: open
owner:
branch:
claimed_at:
depends: [lighting-gi-0010]
metric: lighting/static_step_max_levels (largest per-frame 16 x 16 block step in a still view after warm-up)
---

## Goal

Find and remove the single-frame steps that `lighting.sun`'s horizon term shows in a still
view. lighting-gi-0010 measured them; they predate its view-targeted pages.

## What is known (lighting-gi-0010, 2026-12-12, L40S)

- Still camera at the vv014 pose. After warm-up, 1 to 3 of 1,500 16 x 16 blocks step by 13 to 19 luma levels in one frame. This shows in the horizon-term debug view (`--sun-vis-debug horizon`) and as 5 to 14 levels in beauty. The steps are on shadow edges (thin shadow fingers on the Olympus face).
- They happen with fades (30 frames) and with hard level switches (`STW_HZ_FADE=1`) alike. They also happen on the frame the view-target list is first set, before any target page is generated: the only events then are data-page uploads (48 pages) and the hash-table rewrite in `HorizonGpu::upload`.
- Capping the near-march data level to the app's near plan (so uploads cannot switch it) changed nothing. Near-data residency of the march is therefore not the cause.
- Candidates not yet tested:
  - the hash table rewrite in `upload` (probe order or length while the pass reads it);
  - `clear_pages` running;
  - TAA history rejection on a shadow-edge change;
  - the near plan's swap-in every 90 frames.
- With targets off (`STW_HZ_TARGETS=0`) the still run shows no steps over 2.7 levels. The triggers are therefore the events listed above, not noise.

## Repro

```sh
# script: still view, targets requested from frame 600
printf '0.0 button right down\n16.0 quit\n' > /tmp/static.txt
STW_HZ_TARGETS=600 tools/gpu-lock --shared target/release/stw --headless --no-hud --materials analytic --trees --forest \
  --stand 40.684627,-111.79797,145.627,14.637 --eye 5 --fov 16.342 --size 1920x1285 --utc 2008-06-12T00:52 \
  --input-script /tmp/static.txt --record out/steps/v.mp4 --record-fps 50 --record-width 960 \
  --sun-vis-debug horizon --stats out/steps/stats.jsonl
```

Per-frame block steps: decode the video to luma, take 16 x 16 block means, and print the frames where a block steps by more than 3 levels. `layers/lighting-gi/tools/block_steps.py out/steps/v.mp4` prints them. Map video time to engine frames with the stats `wall_ms`. The steps appeared near engine frames 630 and 735.

## Acceptance

- Root cause named, with a run that switches it off and shows the steps gone.
- Still-view max block step after warm-up at most 3 levels in the horizon debug view, with targets on (the targets-off floor is 2.7).
- No cost regression in `lighting.sun` (vv014, exclusive lock).
