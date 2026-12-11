---
id: spikes-s5
layer: spikes
title: "S5: grow a real tree deterministically; measure cost, size, and replay exactness"
status: review
owner: claude-agent-s5
branch: worktree-agent-af2fac0fba4d5285d
claimed_at: 2026-12-10
depends: []
metric: seconds to grow one 80-year conifer; MB of grown structure; replay hash equality
---

## Question

ADR 0007 (world state) and the Two Trees milestone assume a growth simulation can produce a believable individual tree from a seed and environment, deterministically, at a cost that allows promoting trees on demand. Is that true, and what does it cost?

## Acceptance

- A growth model from the literature (e.g. space colonization, Runions et al. 2007; self-organizing trees, Palubicki et al. 2009) growing a Douglas fir or subalpine fir year by year with light competition, in pure Rust, all discrete decisions from integer hashing.
- Measured: wall time to grow 80 years (single thread and parallel), size of the grown branch graph (MB) raw and compressed, and size of the event-log entry that reproduces it.
- Replay test: grow twice from the log, hashes identical; also on a second thread count.
- Visual: the grown tree at ages 10, 40, 80 (simple render or orthographic line plot), in the gallery.
