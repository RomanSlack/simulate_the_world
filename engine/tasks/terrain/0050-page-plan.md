---
id: terrain-0050
layer: terrain
title: No waits in the job setup, and height pages resident before the flight needs them
status: review
owner: fast-pages
branch: swarm/fast-pages
claimed_at: 2026-12-25T00:00:00-07:00
depends: [terrain-0021, terrain-0048]
metric: flight/fallback_mean
---
Follows terrain-0048, which found that a page is late because of the round trip, not the order.

Only terrain's height pages (which also give the normal tiles and the horizon pages' data) are
streamed from disk. Ecology, land cover, river and snow data are read whole at the start.

Count without a GPU: `cargo run --release -p stw-terrain --example page_flight PATH`.

Acceptance: on the 1,000 mph path and the Dive the median page is there on the frame that first
needs it (was 4 frames late), fewer pages read, page contents unchanged, frame never waits, still
pictures equal within the noise of two runs (the plan is on with `STW_TERRAIN_PLAN=1`).

Not covered: a turn that starts from rest is still 4 frames late (nothing predicts it), and the
first frame of a run or jump.

State 2026-12-25: the job setup no longer waits for other threads (default on). The plan meets the
goal in the simulation only and is off by default; see the terrain README for what is open.
