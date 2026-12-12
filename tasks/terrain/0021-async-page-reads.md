---
id: terrain-0021
layer: terrain
title: Asynchronous page reads with prefetch along the view and motion direction
status: claimed
owner: claude-agent-terrain5
branch: terrain/0021-async-pages
claimed_at: 2026-12-11
depends: [terrain-0020, terrain-0018]
metric: spin.txt replay (valley-view-0002), 5 runs - frames after startup with more than 1,000 missing near the eye; render-thread CPU stalls over 10 ms from page IO
---

## Goal

Page data must never be read from disk on the render thread. Pages v4 (terrain-0018, 7.6 GB, 5.1 GB at L23) are read whole into memory at startup today; cold reads during flight would stall residency. Read pages on a worker thread, upload only pages that are already in memory, and prefetch the pages around the eye and ahead of its motion so a turn or a move finds them warm.

## Acceptance

- spin.txt across 5 runs: no frame after startup with more than 1,000 missing near the eye.
- No render-thread CPU stall over 10 ms from page IO, including cold reads (file cache dropped).
- Determinism and crack bench gates unchanged; dive stills unchanged.

## Notes

- Lead, 2026-12-11: yes to async page reads with prefetch along the view and motion direction; v4 pages are bigger, so cold reads will be worse.
- terrain-0021a (split out at the lead's request, pushed first): mmap the level files, `get()` unchanged. v4 on the local desktop: page open 14 to 58 s to 0.2 to 1.7 s, engine peak RSS 12.8 GB to 0.79 GB.
