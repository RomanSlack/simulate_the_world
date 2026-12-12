---
id: snow-ice-0001
layer: snow-ice
title: Spec the snow layer and put measured snow on the Wasatch in the Dive
status: claimed
owner: claude-agent-snow1
branch: snow-ice/0001-spec-and-first-snow
claimed_at: 2026-12-11
depends: []
metric: maturity/snow-ice (M0 to M1, then M2); snow cover agreement with a measured snow map for the chosen date
---

## Goal

The owner just watched fresh snow fall on the Wasatch and wants the Dive to show it. Write `layers/snow-ice/README.md` (M1) and get a first, measured, in-budget snow cover into `apps/stw` behind a flag (path to M2).

## Context and open problems (hypotheses, test them)

- The world has no consistent date: sun 2026-10-01 (engine.rs), clouds ERA5 2012-06-25, land albedo a 2019 to 2023 MODIS composite, epoch ADR 0004 is the 1991 to 2020 climatology. A fresh snowfall is a dated event, not a climatology. Decide (and propose an ADR if it crosses layers) how the world gets a date and how snow follows it. Candidates: a real post-storm date from measured data (MODIS MOD10A1 / VIIRS daily snow cover, SNODAS 1 km depth and SWE, ERA5-Land snow depth), versus a climatological snow line by day of year.
- Measured data in, generated detail below (README principle 3): snow cover and depth from data at its resolution; below it, procedural redistribution (wind drift, slope shedding, aspect, tree interception, sun crusts) consistent with the coarse mean (rule 4, ADR 0010).
- What fresh snow looks like is the realism spec: very high albedo (about 0.8 to 0.9 visible, falls with grain growth and near-IR), strong forward scattering, sparkle from facets, blue in shadow from sky light, trees holding snow on branches, rocks and shrubs poking through thin cover, smooth wind-loaded surfaces. Cite sources with numbers.
- Downstream it touches terrain albedo (ADR 0016 ground albedo to the atmosphere), materials (rule 9 detail, ADR 0018, another agent is on materials-0002 now), trees-conifer, ecology. Stay in your layer; publish a contract (snow cover fraction, depth, age per planet-fixed cell) and propose the hooks.
- The owner may drop photos of the fresh snow into `$STW_DATA/inbox/wasatch-snow-photos/` (needs-you item). They are evaluation references only (`bench/references/` rules), never textures.

## Acceptance

- `layers/snow-ice/README.md` complete per `layers/_TEMPLATE.md`: numbers with sources, bands B0 to B5, contract, budgets, 3+ metrics (one data-accuracy metric against a held-out snow map).
- Snow data for one chosen real date ingested through `pipeline/` into `$STW_DATA` (no data in git).
- `--snow` in `apps/stw`: snow cover shading terrain from orbit to the summit, live-engine stills along the whole golden path and `orbit_shots_check.py` passing, in gallery. Cost measured on the 4070 SUPER (shared lock for correctness runs, exclusive for timings).
- Cover fraction vs the measured map for that date reported (and vs a held-out day or sensor).
