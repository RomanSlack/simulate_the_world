---
id: spikes-s5c
layer: spikes
title: "S5c: fix conifer crown density (gap fraction 0.6 vs 0.28-0.42 measured) and generalize the realism score"
status: review
owner: claude-agent-s5c
branch: worktree-agent-a347950d40aa2e42e
claimed_at: 2026-12-10
depends: [spikes-s5b]
metric: crown gap fraction vs measured (0.28-0.42); held-out realism score (must improve, not only the tuning set)
---

S5b found branch architecture already in published ranges but crowns too open because the light model sheds foliage that new growth shades, and its realism gain did not hold on the held-out photos (only 2). Fix the growth model's foliage retention and light response with sources (shade tolerance of subalpine fir and Engelmann spruce, needle retention, shoot clumping), enlarge the reference set (more licenced photos, more held-out), and climb with every attempt logged. Report held-out scores only as the success criterion.
