---
id: trees-conifer-0004
layer: trees-conifer
title: Archetype library@1 and the base generator that fits archetypes to ecology instances
status: open
owner:
branch:
claimed_at:
depends: [trees-conifer-0002, ecology-0006]
metric: trees-conifer/recipe_vs_grown_ks; ecology/crown_area_contract_err
---

## Goal

Build `library@1` offline (species x site x competition x age x 32 variants, edge and closed classes grown inside stands) and the base generator that picks and fits an archetype for each `ecology.tree` instance ([README](../../layers/trees-conifer/README.md), "Growth simulation vs recipe trees").

## Acceptance criteria

- Library rebuild is deterministic (manifest of archetype hashes identical across two builds); size and build time recorded (budget <= 3 GB).
- `recipe_vs_grown_ks` <= 0.1 on branch angle, branches per whorl, crown ratio.
- Projected crown area of fitted archetypes within 5% of the instance target for >= 99% of 10^5 instances.
- Report `repetition_index` on a 1,000-tree synthetic stand render.
- No em-dashes.

## Split (2026-12-11)

A minimal procedural archetype per species (no grown library) moves to trees-conifer-0020 for the near conifers. This task keeps library@1 and the base generator.
