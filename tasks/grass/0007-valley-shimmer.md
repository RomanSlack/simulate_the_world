---
id: grass-0007
layer: grass
title: Reduce shimmer on the native 1080p Valley View walk
status: claimed
owner: codex
branch: grass/0007-valley-shimmer
claimed_at: 2026-12-14
depends: [grass-0005]
metric: grass/tflick
---

Compare motion against a supersampled live-engine reference on a repeatable path.
Preserve the existing tuft distribution and ground brightness. Reduce mean temporal
luma error without increasing frame error. Check the skyline separately. Include
native 1920 by 1080 walk footage and record the limits of the measurements.

The grass-only filters lost cover. Include the app presentation pass and matching
headless recording size in this task to test a 2:1 resolve without changing any
layer contracts or the default resolution. Compare native, point and area samples.
