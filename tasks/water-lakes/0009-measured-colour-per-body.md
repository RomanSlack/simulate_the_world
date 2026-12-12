---
id: water-lakes-0009
layer: water-lakes
title: Measured June colour per lake body, scored on the live render
status: review
owner: claude-agent-lakes
branch: water-lakes/0003-water-bodies-and-surface-pass
claimed_at: 2026-12-12
depends: [water-lakes-0003, water-lakes-0004]
metric: lakes.colour_err
---

## Goal

Requested by the lead on 2026-12-12 after the water-lakes-0003 stills: Utah Lake rendered as a dark grey disc (the reconstructed clear set) while the real lake is very turbid and milky green-tan in June, and the GSL should read greenish-blue. Give each body optical properties fitted to measured satellite water colour (HLS or Landsat, June, the same source as terrain's albedo), score `lakes.colour_err` on the render, post an A/B.

## Acceptance criteria

- Each body's IOP set fitted to measured June reflectance, with a held-out check.
- `lakes.colour_err` measured on the live render (not only the CPU model), per channel, <= 25%.
- A/B stills from the live engine in the gallery.

## Result (2026-12-12)

See layers/water-lakes/README.md, metrics table and log. Body colour (1 m/s) passes for Utah Lake (held-out 2023 HLS) and the GSL clear June state; the engine at its 4 m/s placeholder wind fails through glint, which water-lakes-0005 owns (fetch-limited slope variance and real wind).
