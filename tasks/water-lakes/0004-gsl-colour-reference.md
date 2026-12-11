---
id: water-lakes-0004
layer: water-lakes
title: "Great Salt Lake and Utah Lake optical properties, with a Landsat colour reference for the natural-salinity lake"
status: claimed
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
