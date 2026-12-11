# ADR 0004: Baseline epoch is the "Natural Present" (NP-1991-2020)

**Status:** Proposed
**Date:** 2026-12-10
**Affects:** `pipeline/`, `ecology`, all plant and animal layers, `water-lakes`, `weather`

## Context

The vision is Earth "as if humans had never built anything", with the original framing of "50,000 years ago, but without an ice age." 50,000 years ago the region was in the last glacial period; Lake Bonneville rose from about 30,000 years ago, peaked about 18,000 years ago, and the Holocene began about 11,700 years ago. A literal past epoch would mean different terrain, climate, and megafauna. Research: [../research/03-earth-data-salt-lake-valley.md](../research/03-earth-data-salt-lake-valley.md).

## Decision

The first world is the **Natural Present**, build id prefix `NP-1991-2020`:

- Today's geology and terrain (lidar), with human landforms undone (mines, pits, roads, dikes, causeways, urban grading).
- Climate from 1991 to 2020 normals.
- Great Salt Lake at a natural level of roughly 4,200 to 4,207 ft.
- Native plant communities (pre-settlement reconstructions) and native fauna of roughly 1800 to 1840.

Deep time (Lake Bonneville, glacial Wasatch) is a future `time-slider` layer, not the baseline.

## Alternatives considered

| Option | Why not |
|---|---|
| Literal 50,000 years ago | Ice-age climate and different terrain; contradicts "no ice age" |
| "Humans never existed" counterfactual | Would plausibly include mammoths and horses; unconstrained by data |
| Present day as-is | Cities and roads, which the vision excludes |

## Consequences

- Un-humaning terrain is a real task track (Bingham Canyon pit is about 4 km wide and 1.2 km deep).
- LANDFIRE fire regimes include Native American burning; we accept that as part of the natural baseline.

## How we would know we were wrong

The owner wants a different epoch, or un-humaning proves unworkable for a key area (then choose the least-modified data and document it).
