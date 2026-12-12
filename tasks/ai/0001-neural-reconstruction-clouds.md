---
id: ai-0001
layer: render-core
title: "Spike - neural reconstruction of the clouds pass trained on our own full-quality output"
status: open
owner:
branch:
claimed_at:
depends: []
metric: clouds p99 on the 4070 SUPER at equal temporal_err and FLIP
---

## Goal

See docs/research/08-ai-and-hardware-acceleration-direction.md (owner direction 2026-12-11: use the GPU's AI and ray tracing hardware to get more realism for less cost). Build the smallest version that answers the question in the metric, on the live Dive app where possible, measured on the RTX 4070 SUPER (exclusive gpu-lock, clocks logged) and the L40S.

## Acceptance

- The metric, before and after, on both GPUs; a recommendation (pursue, change, drop) with reasons in the research note's log.
- Determinism rule 3 respected (learned or hardware results only for continuous values, within a stated tolerance); pop gate and scale consistency checked where the output is visible.
