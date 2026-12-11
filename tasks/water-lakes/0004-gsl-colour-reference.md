---
id: water-lakes-0004
layer: water-lakes
title: "Great Salt Lake and Utah Lake optical properties, with a Landsat colour reference for the natural-salinity lake"
status: review
owner: claude-agent-waterref
branch: water/refs-gsl-osoaa
claimed_at: 2026-12-11
depends: [water-lakes-0001, ocean-0003]
metric: lakes.colour_err
---

## Goal

Define IOP sets for the undivided Great Salt Lake at about 15% salinity (Dunaliella viridis, brine refractive index 1.361, minerals), the brackish delta bays, Utah Lake (clear-water natural state and today's turbid state as a provenance-flagged alternative) and alpine tarns; and build the colour reference that tests them.

## Context

Water-lakes spec, Decision 1 (colour bands are a salinity gradient; no pink arm). There is no photograph of the natural lake, so the reference is the south arm on dates when its measured salinity sat inside the natural 13 to 17% range.

## Acceptance criteria

- A dated list of south-arm salinity measurements (USGS or Utah DNR) and the Landsat 8/9 Collection 2 Level-2 scenes within 10 days of each date with clear sky over the open south arm, chosen by a fixed script; June scenes preferred (the bench date), with the brine-shrimp grazing season stated.
- Reference Rrs at OLI bands 2, 3, 4 over fixed open-water polygons away from shores and deltas, in `bench/refs/public/lakes/` (small tables only, never images used by the engine).
- `lakes.colour_err` scoring script; first measurement of the IOP set: **<= 25% per band** target.
- Sources for every IOP number, or UNVERIFIED with the plan to pin it. No em-dashes.

## Results (2026-12-11, claude-agent-waterref)

- Dated salinity list and scene selection: `layers/water-lakes/tools/gsl_ref.py` (fixed script). 189 USGS surface sampling dates in Gilbert Bay, 64 at 13 to 17 wt%; 142 Landsat 8/9 C2 L2 scenes within 10 days, 82 kept after the QA_PIXEL clear-water test (>= 95% per box) and an LaSRC over-correction QC; 9 in June (2015, 2021, 2022). Grazing season stated with data: Secchi 2.1 to 3.7 m May to September, 0.5 to 0.8 m November to April. **Met.**
- Reference Rrs at OLI bands 2, 3, 4 over three fixed boxes (each at least 3.4 km from non-water at the 2022 low): `bench/refs/public/lakes/gsl_rrs_reference.json` and `gsl_rrs_scene_box.csv`, plus the salinity, Secchi and polygon tables and source manifests. **Met.**
- `lakes.colour_err` scoring script `layers/water-lakes/tools/colour_err.py`; first measurement of the `gsl_open` set (3 parameters fitted on odd years, scored on even years): June -23 / -27 / -8% vs all June scenes, -24 / -48 / -48% vs the held-out 2022 June bloom; per scene 24 / 27 / 31%. **Target (<= 25% per band) not met.** The June reference is bimodal (grazed clear years vs the 2022 bloom).
- IOP sets with sources or UNVERIFIED and a plan: `layers/water-lakes/iop_sets.json` (open lake, delta bays, Utah Lake today and natural, alpine tarns). **Met** (many values UNVERIFIED, each with a plan).
- Details, tables and next steps: layers/water-lakes/README.md, section "Colour reference and IOP sets"; every attempt in layers/water-lakes/experiments.jsonl.
