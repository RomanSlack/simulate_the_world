---
id: trees-conifer-0016
layer: trees-conifer
title: "Stand shader follow-ups: robust field loading, sourced leaf optics, exclusive timing, concavity noise"
status: claimed
owner: claude-agent-forest1
branch: trees-conifer/0016-forest-followups
claimed_at: 2026-12-11
depends: [trees-conifer-0015]
metric: vv014 mountain band b* vs photo (9.4); trees_conifer_stand GPU p99 at the vv014 view (exclusive, L40S)
---

## Goal

The lead's requests after merging trees-conifer-0015 (`--forest`). (1) A missing ecology field warns and turns the forest off instead of panicking. The wasatch crop also goes to the owner's local `$STW_DATA`. (2) Crown colour: the b* of the vv014 mountain band was 2.9 against the photo's 9.4. Source the leaf optics, and check them against terrain-0017's per-community HLS numbers. (3) An exclusive timing of the telephoto p99 (3.35 ms in a shared run). (4) The speckled concavity term. Then report whether the stand is ready for the `--stand` profile.

## Acceptance

- `--forest` without the field runs, with a warning.
- vv014 b* closer to the photo without losing the contrast spectrum or the dark-stand fraction.
- Exclusive L40S timing with clocks verified; p99 within the 1.0 ms proposal, or the reason it is not, and the fix.
