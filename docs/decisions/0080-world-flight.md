# ADR 0080: Regional flight data at launch

**Status:** Proposed
**Date:** 2026-12-14
**Affects:** terrain, launcher, weather front preset

## Context

The global height pyramid stops at L11 and the surface colour pyramid at A10.
An aircraft at 2,250 m above the surface can resolve metres per pixel. One
A10 cell can hide an entire valley. The owner wants real-scale ranges,
forests and snow at cloud height outside the Wasatch. See the
[flight experiments](../research/world-flight.md).

## Decision

Use a separate contemporary Fly preset outside the existing Utah rectangle.
Retain the current Walking and Wasatch paths. Keep measured heights at scale.
Contemporary imagery may include settlements. Omit building geometry. ADR 0004's natural baseline stays separate.

Prepare one bounded area before startup. Store measured rasters and derived
pages only under `$STW_DATA`. Supply the existing binary with the normal
terrain and albedo directory overrides. Use the global pages as ancestors
and feather the regional samples into them. Downloads, decoding and page
creation precede the GPU lock. No network calls on the render thread.
Keep the current frame budget and binary page contracts.

## Alternatives considered

| Option | Tradeoff |
| --- | --- |
| Static world at 10 m | The RGBNIR source alone is multiple terabytes. |
| Hot replacement of page sets | Requires asynchronous residency and lifetime contracts for the shared maps, GPU texture atlas, camera ground query and shadows. |
| Photogrammetry tiles with captured lighting | Hard to relight consistently at a different time of day. |

## Consequences

First visits depend on connectivity and have a preparation cost. Cached
revisits can use local files. A long flight eventually reaches the coarser
world again. A present-day colour composite can contain shadows and clouds
from its acquisition dates. The simulated clock drives the new lighting,
independently of those dates.

## How we would know we were wrong

Inspect border crossings for jumps or rectangular seams, track missing
pages, run the 1080p gate and compare cloud motion and ridge silhouettes at
fixed poses. If detailed coverage runs out during a typical flight, move
to predictive in-flight loading with the previous level retained until
the next is ready. No change to the canonical Dive without review.
