---
id: flight-camera-0010
layer: flight-camera
title: Fly-to between any two bookmarked addresses
status: open
owner:
branch:
claimed_at:
depends: [flight-camera-0001, world-state-0001]
metric: flight-camera/flyto_frame_p99_ms and streaming misses during fly-to
---

## Goal

Given two addresses (for example two trees on opposite sides of the planet), generate a smooth path: rise with speed proportional to distance from the surface, travel, descend, and arrive framing the target object. Must respect the v/d cap from the flight-camera spec so streaming load stays bounded.

## Acceptance criteria

- Works for pairs 10 m, 10 km, and 10,000 km apart.
- Bench path `flyto-two-trees` defined; p99 frame time and streaming-miss counts reported.
- Arrival pose deterministic for a given pair.
