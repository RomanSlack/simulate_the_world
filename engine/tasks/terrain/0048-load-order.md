---
id: terrain-0048
layer: terrain
title: Page loads and uploads follow the camera, coarse pages first
status: review
owner: scout-streaming
branch: swarm/scout-streaming
claimed_at: 2026-12-24T21:40:00-07:00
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
