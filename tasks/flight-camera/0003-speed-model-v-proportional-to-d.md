---
id: flight-camera-0003
layer: flight-camera
title: "Interactive speed model: v = k d, v/d cap, asymmetric distance filter"
status: claimed
owner: claude-agent-camera
branch:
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
