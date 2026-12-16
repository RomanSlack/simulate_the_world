# Layer: <Name> (`<id>`)

> Copy this file to `layers/<id>/README.md`. Keep it current: it is the first thing an agent reads before touching this layer.

**Maturity:** M1 (Specced)
**Bands:** e.g. B2-B5
**Depends on:** e.g. `terrain`, `procgen-core`, `wind`
**Depended on by:** e.g. `sound-wind`

## Purpose

What part of reality this layer is responsible for, in two or three sentences. What it is explicitly *not* responsible for (name the layer that is).

## What reality looks like

Describe the real phenomenon with numbers: sizes, densities, colors (measured reflectance if known), motion frequencies, how it changes with elevation, season, time of day. Cite sources. This section is the spec; the implementation chases it.

## Representation per scale band

| Band | Representation | Source (data / procedural) | Handoff to next band |
|---|---|---|---|
| B2 | | | |
| B3 | | | |

## Inputs

Data and other layers' outputs this layer reads (with the contract it expects).

## Outputs (contract)

What other layers may rely on. Changing this requires an ADR.

## Budgets

- GPU time: X ms of the 10 ms frame at the worst point of The Dive
- VRAM: X MB
- Disk (cached tiles): X GB

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| | | | |

## Reference material for evaluation

Real photos, measurements, papers used to judge realism. Evaluation only: never used as textures or assets.

## Open questions

## Log

Short dated entries for notable changes, with scorecard deltas.
