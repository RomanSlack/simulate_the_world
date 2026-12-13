---
id: terrain-micro-0010
layer: terrain-micro
title: Reject steep silhouette depth samples in terrain tangents
status: claimed
owner: Codex
branch: terrain-micro/0010-silhouette
claimed_at: 2026-12-13T08:40:45-07:00
depends: [terrain-micro-0002]
metric: terrain-micro.silhouette_errors
---
Reject foreground depth in adjacent terrain normals. Compare the dark
rectangles beside exposed trunks at x375 y632 in forest-16-micro.jpg.
