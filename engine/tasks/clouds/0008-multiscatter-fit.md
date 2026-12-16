---
id: clouds-0008
layer: clouds
title: "Fit the multiple-scattering octaves to libRadtran slabs and Mitsuba cumulus"
status: open
owner:
branch:
claimed_at:
depends: [clouds-0002, clouds-0003, clouds-0006]
metric: clouds.slab_reflectance_err
---

## Goal

Replace the hand-tuned Wrenninge (a, b, c) and octave count with values fitted to the references, so cloud brightness comes from physics rather than taste.

## Context

See the spec's Lighting section. Frostbite and UE expose these values as artist controls; here they are fitted parameters in `CloudParams`. The fit must keep a <= b (energy conservation, Hillaire 2016 section 5.8).

## Acceptance criteria

- **Fit:** use the slab cases from clouds-0002 and hold out one case (tau 16, sun 60 deg) from fitting. `clouds.slab_reflectance_err` <= 10% on every case, including the held-out one.
- **No regression (Pareto rule):** `clouds.flip_vs_pathtraced` does not get worse beyond noise on any of the four Mitsuba views. Report before and after for each view.
- **Experiment log:** log every attempt in `layers/clouds/experiments.jsonl`: octave counts 2 to 4, and fits with and without the 3D views.
- **If tau 64 misses 10%:** say so with numbers, and open a task for the next candidate (a precomputed transfer table or a neural predictor) with its cost estimate.
- No em-dashes.
