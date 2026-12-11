# Gallery 2026-12-10

- `01-s0-contact-sheet.jpg`: Spike S0, one frame per factor of 10 in camera distance, from 10,000 km (whole planet, top left) down to 10 micrometres (bottom left). Each colour is a nested grid level with cells 10x smaller than the last; the finest cells are 1 micrometre. Lines stay crisp at every scale.
- `02-s0-orbit-1e7m.jpg`: the starting frame, 10,000 km out. The small square on the globe is the nested grid over Twin Peaks.
- `03-s0-ten-micrometres.jpg`: the final frame, camera 10 micrometres from the target at a 30 degree angle. The pink cells are 1 micrometre wide, on a planet 6,371 km in radius.
- `04-s0-dive.mp4` (local only, 22 MB, 20 s): the whole zoom as video. Open it from this folder.
- `05-s0-precision-chart.png`: worst position error on screen at each scale. Our method (blue) stays under 0.001 pixel from orbit to micrometres; storing positions naively in 32-bit floats (orange) passes 1 pixel of jitter at about 1 km and is unusable below 1 m.
- `10-s1-terrain-flight-sheet.jpg`: Spike S1, first real terrain, generated live on the GPU from integer tile addresses (no stored meshes). Frames: 30 km up; 1000 mph at 100 m (three frames); descending; 2 m above ground. Bland colours and heavy fog: this spike measured cost, not beauty.
- `11-s1-terrain-flight.mp4` (local only, 9 MB): the whole 11-second flight.
- `12-s1-cost-chart.png`: cost per frame. Generating new terrain (green, about 0.06 ms) was the feared risk and is nearly free. Drawing (blue, about 1 ms) is fine. The naive CPU code that decides which tiles to draw (orange) blows the 10 ms budget: that work has to move to the GPU.
- `70-s1b-compare-sheet.jpg`: Spike S1b, same frames (1000 mph at 100 m; 27 m; 7 m) at the 2 px target. Columns: S1 with CPU tile selection; S1b with tile selection on the GPU; S1b with a compute (software) rasterizer instead of the hardware one; the same with each compute-rasterized cluster in its own colour. The first three match to 50 to 78 dB PSNR, no holes.
- `71-s1b-cost-chart.png`: cost per frame. Left: CPU time drops from 10 to 100 ms (S1) to about 0.5 to 1 ms (S1b, whole frame). Right: GPU tile selection about 0.2 ms; drawing 10 to 15 M triangles costs about 0.9 to 1.3 ms in hardware and 0.7 to 0.9 ms with the compute rasterizer. The orange line is what S1 reported for the same drawing: its GPU was mostly at 660 MHz instead of 2,835 MHz.
- `72-s1b-compute-raster-crop.jpg`: full-resolution crop of a compute-rasterized frame at 2 px triangles (about 10 M triangles on screen, all drawn by our own compute shader with 64-bit atomics).
- `73-s1b-flight-compute-raster.mp4` (local only, 11 MB): the whole flight at the 2 px target, drawn entirely by the compute rasterizer.
