---
id: s16-dive-flyin-video
layer: spikes
title: S16, orbit-to-valley fly-in video from today's layers (Dive v1 preview)
status: claimed
owner: claude-agent-dive1
branch: spikes/s16-dive-flyin
claimed_at: 2026-12-11
depends: [s15-valley-shot]
metric: none (showcase); per-frame cost per stage reported, honest labelling is the acceptance
---

## Goal

The owner wants to see the Dive: a continuous flight from orbit (about 10,000 km) down into the Salt Lake Valley, ending standing on the valley floor looking at Twin Peaks (S15's hero view). The only existing orbit video is S0 (2026-12-10, crude stand-in colours). Build it again from what exists today: real elevation (GLO-90 global pyramid, 1 m lidar near the valley), the atmosphere layer's sky and haze, celestial sun, the ERA5 cloud field, and S15's composite as the ground-level end state, along the golden path `bench/paths/dive-orbit-to-valley.path.toml` (or flight-camera's path tool).

## Acceptance

1. A preview (480p or 720p, 10 to 20 s) in the gallery within the first hour or two, so the owner sees something soon.
2. A 1080p version (20 to 30 s, 30 or 60 fps), under 50 MB, in the gallery, captioned.
3. A caption and README table saying for each stage what is a shipped layer, a spike, or a stand-in, and the measured cost per frame per stage (L40S), with which stages are real-time today and which are offline stand-ins.
4. Frame-to-frame coherence: no popping between levels of detail that is not called out.
5. GPU work in chunks under 5 minutes per gpu-lock hold.
