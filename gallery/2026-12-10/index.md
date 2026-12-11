# Gallery 2026-12-10

- `01-s0-contact-sheet.jpg`: Spike S0, one frame per factor of 10 in camera distance, from 10,000 km (whole planet, top left) down to 10 micrometres (bottom left). Each colour is a nested grid level with cells 10x smaller than the last; the finest cells are 1 micrometre. Lines stay crisp at every scale.
- `02-s0-orbit-1e7m.jpg`: the starting frame, 10,000 km out. The small square on the globe is the nested grid over Twin Peaks.
- `03-s0-ten-micrometres.jpg`: the final frame, camera 10 micrometres from the target at a 30 degree angle. The pink cells are 1 micrometre wide, on a planet 6,371 km in radius.
- `04-s0-dive.mp4` (local only, 22 MB, 20 s): the whole zoom as video. Open it from this folder.
- `05-s0-precision-chart.png`: worst position error on screen at each scale. Our method (blue) stays under 0.001 pixel from orbit to micrometres; storing positions naively in 32-bit floats (orange) passes 1 pixel of jitter at about 1 km and is unusable below 1 m.
- `10-s1-terrain-flight-sheet.jpg`: Spike S1, first real terrain, generated live on the GPU from integer tile addresses (no stored meshes). Frames: 30 km up; 1000 mph at 100 m (three frames); descending; 2 m above ground. Bland colours and heavy fog: this spike measured cost, not beauty.
- `11-s1-terrain-flight.mp4` (local only, 9 MB): the whole 11-second flight.
- `12-s1-cost-chart.png`: cost per frame. Generating new terrain (green, about 0.06 ms) was the feared risk and is nearly free. Drawing (blue, about 1 ms) is fine. The naive CPU code that decides which tiles to draw (orange) blows the 10 ms budget: that work has to move to the GPU.
- `40-s2-chart.png`: Spike S2. Top: GPU time of one terrain kernel through eight shader paths. Slang and hand-written WGSL run equally fast and give bit-identical output; the 18% gap (0.97 vs 0.80 ms) is naga's loop-bounding check, and switching it off matches raw SPIR-V. Bottom: 2,000 tiny dispatches cost wgpu 1 to 6 ms of CPU, and 4.7 ms of GPU when each one gets a barrier, against 0.07 ms CPU as one big dispatch.
- `40-s2-heightfield.png`: Spike S2, the 4096 x 4096 heightfield the benchmark kernel generates (8-octave gradient-noise fBm from integer lattice hashes, -1.09 km to +0.87 km), hillshaded and tinted by height, downscaled to 800 px.
- `40-s2-rayquery.png`: Spike S2, hardware ray query works on driver 580: 64 x 64 rays against one triangle through wgpu's experimental ray query (orange = hit), with zero mismatches against the analytic answer.
- `40-s2-mesh.png`: Spike S2, mesh shaders work on driver 580: one meshlet from a mesh shader (no vertex shader) drawing one triangle through wgpu's experimental mesh pipeline.
- `20-s4-copernicus-hillshade.png`: Copernicus GLO-30 hillshade, whole N40 W112 tile (Salt Lake Valley, Wasatch, Oquirrhs, Great Salt Lake), 3600x3600 posts at ~24x31 m, downsampled (spike S4)
- `21-s4-lidar-hillshade.png`: USGS 3DEP 1 m lidar hillshade, tile x43y450 (Big and Little Cottonwood canyon mouths, 10x10 km), 2020 QL1 east + 2023 SL County west, downsampled (spike S4)
- `22-s4-zoom-30m-vs-1m.png`: Same 2x2 km at the Big Cottonwood mouth: Copernicus 30 m vs lidar 1 m hillshade (~730x more posts per km^2) (spike S4)
- `23-s4-diff-map.png`: Copernicus minus lidar after correct datum handling over tile x43y450; red = canopy and buildings in the DSM; valley open ground median +1.05 m, NMAD 1.23 m (spike S4)
- `24-s4-datum-variants.png`: Height differences on open ground for correct vs naive datum handling; half-converted (one side left orthometric) shifts the median to -16.0 m, the others move it by under 1 m (spike S4)
- `25-s4-alignment-search.png`: Shift search: best fit lidar offset (+1.75, +0.50) m with correct handling; skipping NAD83->ITRF moves it by the predicted ~1.3 m, a half-pixel error by ~19 m (spike S4)
