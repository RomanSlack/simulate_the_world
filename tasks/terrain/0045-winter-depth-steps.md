---
id: terrain-0045
layer: terrain
title: Isolate vertical depth steps under low winter traversal
status: claimed
owner: Codex
branch: terrain/0045-winter-depth-steps
claimed_at: 2026-12-13T14:19:48-07:00
depends: [terrain-0044]
metric: winter/false_vertical_pixels
---
Replay the backlight preset at 51 degrees with layers/weather/front/drift.txt.
Inspect grove-123 at 5.5 and 8 seconds. Grove-119 encoded blade coverage,
snow and depth-normal alignment with up. Black pixels across otherwise gentle
snow became less pronounced after using terrain.normal for snow and correcting
sky normalization. The depth steps remain. Compare with skirts tagged,
measure adjacent tile heights and track the fine page source. Do not assume
the skirt is at fault until the tag matches the affected pixels.

Count pixels within 3 m where depth normal up is below 0.65 but terrain
normal up exceeds 0.85. Target a 90 percent reduction at the two frames
without opening cracks or increasing fallback counts. Check the terrain
crack benchmark and time the same tuft path.
