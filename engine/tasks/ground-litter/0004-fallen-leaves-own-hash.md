---
id: ground-litter-0004
layer: ground-litter
title: Make fallen_leaves.slang stand on its own before it is published
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 6 list of tools/gates.py (fallen_leaves.slang)
---

## Goal

`shaders/fallen_leaves.slang` is a shader that ground-litter can promise to keep stable, and is named under Outputs.

## Context

`apps/stw` (`app.slang`, the resolve) includes it. It is not listed under Outputs on purpose. Read in the code at 5e6476d48, nothing run:

- **Its random numbers come from its user.** It calls `chip_corner`, a private hash of `app.slang` written for rock chips. A change there moves every fallen leaf, and no other shader can include the file. The hash takes no layer id or world seed (hard rule 3).
- **Half of the function is in the app.** `app.slang` turns `season.ground` into a share of ground covered (three leaf layers, drift, litter, fade from 3 to 8 cm of footprint). `fallen_leaves` then fades its shapes from 1 to 3.5 cm. How much ground is covered is a ground-litter decision.
- **No test** that the near leaves and the far mean agree (hard rule 4): the far branch returns `cover * 0.8` and `mean * 0.82`, both by eye.

`duff.slang` uses `chip_corner` too, for the opt-in study of ADR 0052.

## Smallest fix

1. Take the numbers from procgen-core's `pcg4d` (`procgen.slang`), keyed by the cell, the sheet and a ground-litter layer id (ADR 0015: append one to the table if it is missing). The leaves lie elsewhere afterwards, with the same statistics.
2. Move the share calculation from `app.slang` into a function beside `fallen_leaves`, with the drift noise passed in.
3. Then name the file in the README: `q` in metres from the whole-metre ECEF `origin`, `fp` the footprint in metres, `kind` one of ecology's `AUT_*`, result reflectance (linear Rec.709) and share of the pixel.

## Acceptance

- `git grep chip_corner -- layers/ground-litter/shaders/fallen_leaves.slang` finds nothing, and `tools/gates.py` no longer lists the file.
- Averaged over at least 10,000 cells, cover and reflectance at 5 mm and at 40 mm of footprint differ by less than 5%.
- One autumn view under maples, before and after on the same pod: a blind look finds the new one no worse.
