---
id: camera-optics-0006
layer: camera-optics
title: Camera depth of field and shutter motion blur; eye motion-blur policy by human A/B
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [camera-optics-0001, flight-camera-0002]
metric: optics.motion_blur_len_err
---

## Goal

Thin-lens depth of field (N, focus, focal length; B4 to B6) and velocity-buffer motion blur from the shutter time for the camera observer; for the eye, no rendered blur by default, and a small blind A/B study on whether a "display shutter" blur on the `stress-1000mph-100m` path looks more real.

## Context

- README "Motion at 1000 mph": 17 deg/s at screen centre, 128 deg/s at the bottom edge; 0.3 and 2.3 px at 1/1000 s, 5 and 38 px at 1/60 s.
- `vis.motion` from render-core; DOF and motion blur never both in one band (budget 0.13 ms).

## Acceptance criteria

- `optics.motion_blur_len_err` <= 0.5 px at 1/1000 s and 1/60 s on frames 1300, 1800, 2299 of the stress path.
- DOF near and far limits vs the thin-lens formula within 2% on a depth-ladder scene.
- A/B result (at least 3 people, blind, both orders) recorded in the README; default stays "no blur" unless it wins.
