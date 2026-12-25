---
id: terrain-0048
layer: terrain
title: Page loads and uploads follow the camera, coarse pages first
status: open
owner:
branch:
claimed_at:
depends: [terrain-0021]
metric: flight/fallback_mean
---
In fast flight the page loader was first in first out and never forgot a request, and
each upload budget went to the first request's whole chain. Ground behind the camera
was read before ground ahead, and some ground stayed several levels coarser than its
neighbours.

Acceptance: queued loads nobody asked for in 16 frames are dropped, coarse levels load
and upload first over all requests (unit tests in `loader.rs` and `gpu_select.rs`), and
drawn stand-ins (`fallback`) fall in a flight at 577 m/s along the mountain front.

Not covered: `Prefetch` still warms every level at the eye whatever the height, and
`MAX_EDITS` is an assert, not a budget.

Tried and reverted 2026-12-24 (scout-streaming, code at 2df89fd1, tests included): coarse first
loads, dropping stale ones, coarse first uploads. Same 200 frames at 18 m per frame, three runs
each: fallback 43.2, 44.4, 44.3 before, 44.9, 44.7, 43.9 after. The pages were in the file cache,
so loads took under 4 ms and the queue never built up. What is left is latency: a stand-in is drawn
until the GPU's request has gone through the readback ring. Next: ask along the flight direction
before the page is visible, or test this order with cold files, where a queue does form.
