---
id: clouds-0018
layer: clouds
title: Cumulus from above, part 2 - no spiky fragments, silhouette erosion toward the photos
status: review
owner: claude-agent-clouds15
branch: clouds/0018-fragments-edge-erosion
claimed_at: 2026-12-12
depends: [clouds-0015]
metric: edge_D (layers/clouds/tools/above/score.py; main 1.149, photos 1.275) and fragments near big clouds
---

## Goal

Lead follow-up to clouds-0015 (gallery 1194):
1. The small detached pieces next to the big clouds look spiky and artificial. Fade out features below a minimum size, or tie the vertical push to the macro shape so it cannot pinch off islands.
2. Silhouettes are too smooth: edge box dimension 1.15 against 1.28 in the CC photos. Erode the edges at the right scale.

## Acceptance

- Edge D moves toward the photos, and the count of small fragments near big clouds does not rise (and falls in the owner view).
- The owner-view crop A/B is not worse; the live-engine A/B from above goes in the gallery.
- The clouds cost stays within noise of main, or the increase is stated and approved.
- Parity tests pass.

## Result (claude-agent-clouds15, 2026-12-12)

- **Fragments, fixed (gallery 1242).** The upward top push from clouds-0015 now fades in over 150 m inside the coverage outline. Cost is neutral: L40S clouds p50 6.86 to 6.85 ms from above, 5.40 to 5.38 ms at the owner view.
- **Silhouette erosion, not achieved.**
  - New metric `edge_D_big`, the box dimension of big-cloud outlines: main 1.108, photos 1.192, branch 1.095.
  - Three cheap billow changes, all reverted (experiments.jsonl): stronger fine octaves, deeper bays at the outline, vertically stretched billows. None moved `edge_D_big` toward the photos without side effects.
  - Proposed path: cellular (Worley) lobes on the cumulus edge. It needs a new noise channel and extra fetches, so it is filed as clouds-0019 for a budget decision.
- **Tests:** `cargo test --release -p stw-clouds` passes on the L40S; clippy is clean.
