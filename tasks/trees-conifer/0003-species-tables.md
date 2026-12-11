---
id: trees-conifer-0003
layer: trees-conifer
title: Species tables for Engelmann spruce, Douglas fir, limber pine, white fir; arch_score per species
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0002]
metric: trees-conifer/arch_score (per species)
---

## Goal

Parameterize the growth model for the four other Wasatch conifers and score each against published architecture: FVS-UT height-diameter, Bechtold 2004 crown width, Kaufmann et al. 1982 leaf area (ES), crown ratio, branch habit (FNA). Limber pine needs Rauh-model branching (orthotropic laterals), 5-needle fascicles and multi-stem forms.

## Context

- [layers/trees-conifer/README.md](../../layers/trees-conifer/README.md), "What reality looks like" (species, allometry, needle tables with sources).
- [spikes/s5b-conifer-realism/targets.json](../../spikes/s5b-conifer-realism/targets.json): the subalpine fir target format.

## Acceptance criteria

- A target file per species, every range sourced or marked judgment.
- arch_score >= 90 for each species at ages 80 and 150, open grown; diagnostics listed for unverified quantities.
- Gallery: the five species side by side at age 80 (`280-trees-five-species`).
- Fill the UNVERIFIED numbers you can find (needle retention, branches per whorl) in the layer README with sources.
- No em-dashes.
