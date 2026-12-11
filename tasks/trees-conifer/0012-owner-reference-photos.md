---
id: trees-conifer-0012
layer: trees-conifer
title: Ingest the owner's fir photos into the held-out reference set
status: review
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

## Result (claude-agent-trees6, 2026-12-11)

Manifest `layers/trees-conifer/eval/references-tc0012.json` (owner-supplied, licence unknown, evaluation-only; files only under `$STW_DATA/bench/refs/heldout/trees-conifer/`), statistics `refstats-tc0012.json` from `eval/refs.py` (which still reproduces `refstats-s5c.json` and, byte for byte, `refstats-tc0010.json`).

| Inbox file | Decision | Reason |
|---|---|---|
| `images (3).jpeg` | accepted as `abla-24`, held out, clean 0.42 to 1.0 | Segments cleanly against overcast sky above 0.42. Below 0.35 a forested hillside and meadow grass segment as tree (solid band in the mask); a small fir behind the right side reaches 0.41 and moves the 0.4 to 0.5 bin gap 0.33 to 0.37, so that bin is dropped. Not a whole clean crown. |
| `images (2).jpeg` | accepted as `abla-25`, held out, clean 0.38 to 1.0 | Segments cleanly against blue sky down to the forested ridge at 0.37 (mask rows checked). Wind-shaped and sparse: mid-third gap 0.48, above all 15 earlier photos (max 0.47); widths like abla-10's top. |
| `images.jpeg` | rejected | Clump of 4 to 5 leaders. The clean upper part (0.6 to 1.0) segments without leaks, but it measures a clump: top-tenth width 0.117 of height vs 0.021 to 0.082 in all 15 earlier photos, and sky between leaders counts as crown gap. Same reason as S5c's abla-12 and abla-19. |
| `abies_lasiocarpa.jpg` | rejected | Duplicate of abla-10 (correlation 0.999 at 60x80 px). |

growth@4 regrown on the pod (tree hashes identical to trees-conifer-0011's p31 and q03), held-out scores:

| Seed set | S5c's 6 (gate) | `refstats-tc0010` (7) | `refstats-tc0012` (9) |
|---|---|---|---|
| 1 | 75.57 | 70.18 | 70.46 |
| 2 | 77.28 | 72.22 | 72.55 |

Tune unchanged (86.93 / 89.62). The +0.3 on the extended set is all in the S group (upper-third gap median 0.412 to 0.402, spread 0.096 to 0.129; width profile on 9 photos). The I group (30.21) and every whole-crown metric (crown width, centroid, fill, held-out lower-third gap) still rest on the same 3 photos, because neither new photo is clean below 0.38. So the instability this task aimed at is only reduced for the upper and mid crown; the lower crown, the contested part, has no new data.

The `fir-photos` item is removed from `docs/needs-you.json` as specified. The need behind it is not met: whole open-grown crowns against sky with the base visible (the original ask) would still be the most useful photos.
