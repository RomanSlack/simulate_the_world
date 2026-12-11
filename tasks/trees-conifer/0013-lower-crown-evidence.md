---
id: trees-conifer-0013
layer: trees-conifer
title: Lower-crown evidence for open-grown subalpine fir without owner photos
status: review
owner: claude-agent-firrefs
branch: worktree-agent-adfcfe9a5e0b1c622
claimed_at: 2026-12-11
depends: [trees-conifer-0012]
metric: trees-conifer/realism_heldout (lower crown); new evidence line trees-conifer/crown_shape_score
---

## Goal

Strengthen the evidence for the lower crown of open-grown subalpine fir (Abies lasiocarpa). The held-out lower-third gap (0.22 vs growth@4's 0.30) rests on 3 clean photos. Do it without the owner taking photos and without AI-generated images.

## Context

trees-conifer-0010 screened Wikimedia Commons, Openverse and iNaturalist. trees-conifer-0012 added 2 owner photos, neither clean below 0.38 of height. Two tracks:
1. Photos from public-domain or openly licensed sources not yet screened: USDA PLANTS, USFS / FEIS, NPS NPGallery, BLM, USGS, Bugwood / Forestry Images, Flickr Commons.
2. Published crown profile and crown width data for AF, turned into a lower-crown reference.

The gate stays on S5c's original 6 held-out photos.

## Acceptance criteria

- Every accepted or rejected candidate is recorded with source URL, licence and reason. Accepted files go under `$STW_DATA` only.
- Crown data have exact citations. Numbers not read in the primary source are marked UNVERIFIED.
- growth@4 is scored against what was added, as an evidence line, with the gate unchanged.
- Manifest `eval/references-tc0013.json`, README section and log entry, `experiments.jsonl` lines, journal entry.

## Result (claude-agent-firrefs, 2026-12-11)

- **Photos: 0 accepted of 774 recorded candidates.** USDA PLANTS 21 AF images (API down, file-name probe). Bugwood 27 AF records. NPGallery 925 assets, 433 text-filtered, 192 viewed. FEIS 2. USGS 1 relevant hit. BLM has no searchable library (1 item under Flickr US Government). Flickr: 283 thumbnails; Flickr Commons has 0 for subalpine fir. Records: `$STW_DATA/bench/refs/candidates-tc0013/candidates.json` (screening scripts and the literature PDFs beside it). Unscreened: most of Flickr CC BY-SA (543 items for "subalpine fir"), which needs an API key.
- **Crown data** (`eval/references-tc0013.json`): Ferrarese et al. 2015 lidar beta crown profile (27 AF), Brown 1978 section bulk density, FVS crown competition (open-grown convention), Moeur 1981, Crookston 2003 / 2005 and Bechtold 2004 crown width.
- **Tooling:** `conifer-eval crownprofile` (evaluation only; growth unchanged; tree hashes equal the measure runs). Two scripts: `eval/crown_evidence.py` (scoring) and `eval/chart_crown_shape.py` (gallery 650).
- **growth@4's lower crown:**
  - Shape is wrong. growth@4 is a cone, widest at the base. Real AF is near-columnar to 0.3 to 0.4 of crown length, and the lidar and the 6 whole clean photos agree on this.
  - Shape score 34.0 / 34.5 (seed sets 1 / 2), 33.9 on the climb set; growth@3 scores 29.0.
  - Lower-third profile MAE is 0.054, against 0.022 for real trees.
  - Foliage density is top-heavy: the top holds 2.9 to 3.9x the lower crown's foliage per volume, against Brown's 2.0. That points the same way as the gap dispute, but it is diagnostic only.
  - Gate unchanged: 75.57 / 77.28.
- Next: a bullet-shaped lower crown, meaning longer branches at 0.1 to 0.4 of height relative to the base, with denser lower foliage. Score it with the tune photos plus the shape score.
