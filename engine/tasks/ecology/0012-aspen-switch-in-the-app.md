---
id: ecology-0012
layer: ecology
title: The app decides whether aspen groves are planted, not a function in ecology
status: open
owner:
branch:
claimed_at:
depends: []
metric: rule 6 list of tools/gates.py (clones::groves_on)
---

## Goal

`STW_ASPEN` is read in one place, in `apps/stw`, and each layer is told the answer.

## Context

`stw_ecology::clones::groves_on()` reads the environment variable inside a library. `trees-broadleaf` (`species.rs`), the `trees-conifer` stand (`pass.rs`), `grass` (`lib.rs`, `species.rs`) and `apps/stw` (`engine.rs`) each call it. It is off by default while the look of the groves is unfinished (ADR 0113, Proposed). It is not listed under Outputs on purpose: as a contract, a switch for an experiment could only be removed by changing four crates.

## Smallest fix

- If ADR 0113 is accepted and the groves are on for everybody: delete the function and every branch that asks it.
- Otherwise: `apps/stw` reads the variable once and passes a `groves: bool` to the constructors of the three layers.

## Acceptance

- `git grep groves_on -- layers` finds nothing.
- One view of the aspen slope with the switch on and one with it off are identical before and after.
