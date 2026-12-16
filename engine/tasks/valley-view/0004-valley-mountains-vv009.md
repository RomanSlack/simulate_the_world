---
id: valley-view-0004
layer: valley-view
title: The Wasatch from the valley matches photo vv009 (primary) and vv001 (second), long hill-climb
status: claimed
owner: claude-agent-forest1 (scorecard); lead (umbrella)
branch: valley-view/0004-valley-mountains-vv009
claimed_at: 2026-12-12
depends: [terrain-0018]
metric: valley-view/vv009_mountains (bench/mountains/run.sh: luminance and contrast p5/p50/p95, chroma, gully/rib band-pass and structure correlation, haze vs distance)
---

## Goal

See [docs/goals/valley-mountains-vv009.md](../../docs/goals/valley-mountains-vv009.md). Hill-climb the Wasatch as seen from the valley floor against vv009 (Twin Peaks and Broads Fork from Draper) and vv001 (Olympus and Raymond from West Jordan), the same way valley-view-0003 climbs Olympus against vv014.

## Score command

```sh
bench/mountains/run.sh vv009 NAME [extra stw flags]   # and vv001
```

Every merge that touches the mountains reports this command's table for both views, with the contact sheet in the gallery.

## Work streams

1. The scorecard: poses, masks, scores and contact sheet (forest1, this branch).
2. The climb: each gap the scorecard shows gets its own task (lighting, haze, rock, trees, snow).

## Acceptance

Owner score of 9 or more on the side-by-side. Every score within 10% of the photo (structure correlation 0.7 or more).
