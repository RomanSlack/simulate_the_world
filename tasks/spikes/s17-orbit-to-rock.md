---
id: s17-orbit-to-rock
layer: spikes
title: S17, orbit to a rock grain on the Twin Peaks summit, live engine plus S10 talus
status: claimed
owner: claude-agent-dive2
branch: spikes/s17-orbit-to-rock
claimed_at: 2026-12-11
depends: [render-core-0009, s10b-ground-speed]
metric: none (showcase); per-segment real-time frame cost reported
---

## Goal

One continuous-looking video from 10,000 km down to millimetre rock grains on the Twin Peaks summit talus: the Dive app (apps/stw) on `bench/paths/dive-orbit-to-summit.path.toml` down to about 2 m, then the S10b talus renderer (fast options) from 2 m to 1 mm, matched in position, view direction, sun and exposure at the handoff, cross-dissolve labelled. Every segment here is real-time capable on the reference GPU; report measured per-segment frame times (clean timing runs, not the recording run).

## Acceptance

1. 1080p video under 50 MB in the gallery, caption naming the seam and the real-time numbers.
2. Handoff matched: same sun direction (celestial for the path UTC), same exposure, same view; luminance step at the seam measured.
3. README section in the spike folder with reproduce commands.
