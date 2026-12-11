---
id: trees-conifer-0012
layer: trees-conifer
title: Ingest the owner's fir photos into the held-out reference set
status: claimed
owner: claude-agent-trees6
branch: trees-conifer/0012-owner-photos
claimed_at: 2026-12-11
depends: [trees-conifer-0011]
metric: trees-conifer/realism_heldout
---

## Goal

Add the owner's photos (dropped 2026-12-11 in `$STW_DATA/inbox/fir-photos/`) to the held-out set and re-score growth@4, so the held-out spread estimate is less unstable.

## Context

- 4 files dropped. `abies_lasiocarpa.jpg` is a duplicate of existing `abla-10` (downscaled correlation 1.00): skip it.
- New candidates (low resolution, 387 to 468 px wide, web images of unknown provenance: evaluation-only, local only, never in git or the gallery, record "owner-supplied, licence unknown" in the reference manifest):
  - `images (3).jpeg`: single open-grown fir, whole crown against sky. Best of the three.
  - `images (2).jpeg`: wind-shaped open fir on a volcanic slope, mostly against sky; atypical (flagged crown).
  - `images.jpeg`: multi-stem clump; upper crown against sky, lower crown against forest. Use only the clean upper part, or reject if segmentation fails.
- Lead decision: gate stays on the original 6 held-out photos (trees-conifer-0010); report the extended set (with these) as secondary.

## Acceptance criteria

1. Each new photo accepted or rejected by the existing sky/tree segmentation with a recorded reason.
2. growth@4 held-out scores reported on the original 6 and on the extended set, 2 seeds.
3. The inbox item in `docs/needs-you.json` closed (remove it) once the photos are ingested.
