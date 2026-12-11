# Gallery 2026-12-10

- `01-s0-contact-sheet.jpg`: Spike S0, one frame per factor of 10 in camera distance, from 10,000 km (whole planet, top left) down to 10 micrometres (bottom left). Each colour is a nested grid level with cells 10x smaller than the last; the finest cells are 1 micrometre. Lines stay crisp at every scale.
- `02-s0-orbit-1e7m.jpg`: the starting frame, 10,000 km out. The small square on the globe is the nested grid over Twin Peaks.
- `03-s0-ten-micrometres.jpg`: the final frame, camera 10 micrometres from the target at a 30 degree angle. The pink cells are 1 micrometre wide, on a planet 6,371 km in radius.
- `04-s0-dive.mp4` (local only, 22 MB, 20 s): the whole zoom as video. Open it from this folder.
- `05-s0-precision-chart.png`: worst position error on screen at each scale. Our method (blue) stays under 0.001 pixel from orbit to micrometres; storing positions naively in 32-bit floats (orange) passes 1 pixel of jitter at about 1 km and is unusable below 1 m.
- `10-s1-terrain-flight-sheet.jpg`: Spike S1, first real terrain, generated live on the GPU from integer tile addresses (no stored meshes). Frames: 30 km up; 1000 mph at 100 m (three frames); descending; 2 m above ground. Bland colours and heavy fog: this spike measured cost, not beauty.
- `11-s1-terrain-flight.mp4` (local only, 9 MB): the whole 11-second flight.
- `12-s1-cost-chart.png`: cost per frame. Generating new terrain (green, about 0.06 ms) was the feared risk and is nearly free. Drawing (blue, about 1 ms) is fine. The naive CPU code that decides which tiles to draw (orange) blows the 10 ms budget: that work has to move to the GPU.
