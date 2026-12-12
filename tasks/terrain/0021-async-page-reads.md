---
id: terrain-0021
layer: terrain
title: Asynchronous page reads with prefetch along the view and motion direction
status: review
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

## Result (L40S, spin.txt, evaluated with `--no-near-shadows` at the lead's request until lighting-gi's `plan_near` fix lands)

- `loader.rs`: two persistent workers. Loads (GPU page requests) copy a page's GPU words out of the mapped file; warms touch pages within 8 pages of the eye and of the eye 1 s ahead, at every level. The render thread uploads only loaded pages. A/B switch `STW_TERRAIN_SYNC_PAGES=1`; radius `STW_TERRAIN_PREFETCH_R`.
- Cold v4 pages (file cache dropped, container NVMe), render-thread reads (0021a) vs loader:
  - render-thread major faults after startup: 86, 87 vs 7, 7, 7 (the rest come from `horizon.update`'s own page reads at frames 40 to 51);
  - worst frame with a fault: 12.1 to 15.1 ms vs 5.3 ms; worker load latency up to 6.6 ms.
- Acceptance "no render-thread CPU stall over 10 ms from page IO": met (no frame with page faults over 10 ms after startup). On this NVMe render-thread reads also stayed under 10 ms, so the gain is fewer faults and a margin for slower disks.
- Acceptance "no frame after startup over 1k near-eye missing, 5 runs": not met. Warm runs: 1, 0, 3, 2, 0 frames (max 1,155, 508, 1,335, 1,297, 955). Cold: 2, 2, 1. Render-thread reads: 1, 1. The misses are the same in every page mode. They come at the spin starts, where residency hits 8 to 15 ms generating 8,192 clusters: generation-limited, not page-limited.
- With near shadows on (the `--stand` default), lighting-gi-0010's `plan_near` takes 45 ms every 15 frames on the render thread (v2 too): 17 to 29 frames over 1k per run. Routed to lighting-gi (rock1).
- Gates:
  - Determinism as main: pose ok and leaves repeat on summit, valley-walk and stress; drawn repeat false on valley-walk, as before.
  - Dive stills, async vs sync: mean abs diff 0 to 0.48.
  - Path missing and residency p99 within run noise; tests and clippy pass.
