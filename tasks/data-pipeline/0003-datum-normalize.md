---
id: data-pipeline-0003
layer: data-pipeline
title: Normalize stage with known-offset injection tests
status: review
owner: claude-agent-pipe
branch: data-pipeline/0002-0005-chain
claimed_at: 2026-12-10
depends: [data-pipeline-0002]
metric: pipeline/datum_injection_err_m
---

## Goal

`pipeline/normalize/`: transform any catalogued elevation source to the world frame (ITRF2020 at epoch 2020.0, ellipsoidal heights; `core-coords` proposal) using the datum record from the catalog, never the file header.

## Context

Spec: pipeline/README.md, Normalize. S4 (`spikes/s4-earth-data/`): PROJ silently picks null "ballpark" transforms unless the network is off, `only_best=True`, and the target frame and epoch are named; NAD83(2011) to ITRF is 1.35 m horizontal and -0.71 m vertical here; agreement with Copernicus cannot validate the chain (the wrong handling looked better).

## Acceptance criteria

- Injection suite: for each source type (Copernicus EGM2008, 3DEP NAVD88/GEOID12B, NAVD88/GEOID18), inject known errors (each single mistake from the S4 table, plus random 0.1 to 5 m shifts) and recover them; `pipeline/datum_injection_err_m` <= 0.01 m on all.
- At least 5 NGS control marks in the Salt Lake Valley: transformed NAVD88 + NAD83(2011) published values vs published ellipsoidal heights in ITRF (or NCAT output), residual <= 0.02 m.
- Fails closed: a missing grid or an unknown datum record is an error, not a fallback.
- Runs in quick mode in under 60 s on the S4 tiles. No em-dashes.
