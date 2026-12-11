---
id: ecology-0007
layer: ecology
title: Succession-class mosaic and stand age matching BpS reference proportions
status: open
owner:
branch:
claimed_at:
depends: [ecology-0003, ecology-0005]
metric: ecology/succession_prop_err
---

## Goal

Give every cell a succession class and stand age so that, per BpS over the AOI, class proportions match the BpS model's reference percentages, with patch sizes appropriate to each fire regime. M2 version: a deterministic integer-thresholded patch field, plus a design note for the later offline fire-succession simulation.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Community state and placement" point 3; Open question 4 (fire regime).
- Ages feed `PlantInstance.age_yr` and tree sizes; `ecology/size_ks_ratio` against FIA builds on this.

## Acceptance criteria

- `ecology/succession_prop_err` <= 5 percentage points per class for every BpS covering at least 1% of the AOI.
- Patch size distribution per BpS reported (median, p90), with the source of the target sizes cited or marked UNVERIFIED.
- Pure function of (key, world_seed, data): CPU vs GPU 0 mismatches.
- Gallery: succession map over the AOI.
- No em-dashes.
