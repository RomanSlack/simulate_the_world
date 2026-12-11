---
id: flight-camera-0003
layer: flight-camera
title: "Interactive speed model: v = k d, v/d cap, asymmetric distance filter"
status: review
owner: claude-agent-camera
branch: worktree-agent-aa287caaf713f3847
claimed_at: 2026-12-10
depends: [flight-camera-0002]
metric: flight.v_over_d_max_interactive
---

## Goal

Implement the interactive speed model from the spec, with a scripted-input test that flies off the Wasatch front and into the valley floor.

## Context

Spec section 'Speed model and controls'. Default k = 0.46 /s, R_max = 4.47 /s (S1 stress case), d filter: instant drop, 0.5 s rise.

## Acceptance criteria

- Scene `bench/scenes/flight-camera/cliff-dive.input` exists (deterministic input replay).
- `flight.v_over_d_max_interactive` <= 4.47 /s over the whole replay.
- After the cliff edge, speed reaches 63% of its new value in 0.5 +/- 0.05 s.
- Camera never reaches d < 10 um (test drives straight at a surface for 60 s).
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Result (2026-12-10, claude-agent-camera)

- `bench/scenes/flight-camera/cliff-dive.input` exists (`stw.input/1`), on a stand-in vertical cliff until terrain publishes its query.
- Max v/d 4.47 /s (+ 2 ulp rounding). 63.2% of the speed step after the edge in 0.50 s.
- Floor: the spec model alone tunnels below 10 um (exponential approach passes it after 25 s from 1 m, and the floor keeps speed non-zero); a step clamp fixes it. 60 s straight at the ground at k = 0.46 and 4.47: minimum 10.0005 um (k = 0.46) and 10.35 um (k = 4.47), starting 1 m up.
- With a true nearest-surface distance (as the contract asks) the cliff edge is not a step: d grows smoothly from the edge corner. The 63% criterion is a filter step-response test and only means that with a step-like query.
