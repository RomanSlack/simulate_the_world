# Spike S8: from a grass blade down to its cells and stomata

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s8-blade-to-cells.md](../../tasks/spikes/s8-blade-to-cells.md).

**Question:** can one hero grass blade be rendered continuously from 1 m away down to its epidermal cells and stomata (10 um camera distance) within budget, with no visible handoff between surface shading and explicit cell geometry?

**Answer (short):**
- **The zoom works.** 1 m to 10 um, 1920x1080, whole frame (scene + post) at p99 **7.70 ms** and max 7.79 ms GPU, all at full clock. This is a standalone scene, not the engine.
- **The handoff is invisible where it was placed.** At 40 mm the switch from shading to geometry is not measurable against camera motion, and the switch is placed there for that reason.
- **The cost does not fit beside the rest of the frame.** The relief march alone peaks at 7.6 ms at 1 to 2 mm, about 6 ms more than shading only. That is too much next to atmosphere, lighting and post. Paths to cut it are below.
- **Looks:** good at the 1 to 10 mm and microscope scales, plastic at the SEM-like 30 to 300 um scale.

## Rerun

```sh
cargo build --release
# timings (exclusive GPU lock, logs nvidia-smi every 100 ms, about 12 min at 1080p; add `quick` for 960x540 in about 2 min)
/home/roman/simulate_the_world/tools/gpu-lock ./bench.sh
# visuals (shared lock: these timings are not reported)
G="/home/roman/simulate_the_world/tools/gpu-lock --shared ./target/release/s8-blade-to-cells"
$G zoom --video --reps 1 --handoff-mm 40 --tag video   # 20 s video + frame-to-frame change log
$G closeups
$G determinism                                          # GPU vs CPU cell decisions, density, repeat render
$G at 0.95 --quick                                      # any single point of the path
python3 analyze.py        # joins frames with the clock log, keeps full-clock frames, draws the charts
python3 make_gallery.py   # copies 140-s8-* into gallery/2026-12-10
```

Outputs go to `../../out/s8/`.

## Real dimensions used (with sources)

The hero is a flat, cool-season (C3, Pooideae) bunchgrass blade. Blade size follows western-US bunchgrasses. The epidermis follows *Festuca pratensis*, the best measured cool-season grass epidermis found. "Ours" is what the generator produces; densities were measured from the generator by counting distinct cells over 2 x 2 mm (`determinism.json`).

| Quantity | Literature | Ours |
|---|---|---|
| Blade width, length | *Pseudoroegneria spicata* 2-6 mm wide (Flora of North America vol. 24, 2007); *Festuca idahoensis* flat 1-3 mm, 8-25(-35) cm long (Aiken et al., *Festuca of North America*, DELTA) | 3.0 mm, 32 cm |
| Blade thickness | about 150-250 um, UNVERIFIED (no source found) | 200 um |
| Interveinal distance | 180-360 um, mean 270, in 22 C3 grasses (Crookston and Moss 1974, Crop Sci. 14:123, doi:10.2135/cropsci1974.0011183X001400010038x); C3 at least 255 um (Bellasio and Lundgren 2016, New Phytol. 212:485) | 270 um, 11 veins across |
| Adaxial ribs | prominent ribs over the veins, bulliform cells in the furrows (Watson, Macfarlane and Dallwitz, *Grass Genera of the World*, Festuca) | rib relief 24 um, UNVERIFIED height |
| Costal (over-vein) long cells, upper surface | 2-6 files, 108-185 x 4.5-5.9 um, straight walls (Dani and Kovacs 2011, Acta Biol. Szeged. 55:237) | 5 files 5.5 um wide, 100-180 um long, nearly straight walls |
| Intercostal long cells | 15-19 files; next to the vein 144-354 x 10-19 um; between stomata 41-84 x 9.5-16.5 um (Dani and Kovacs 2011) | 16 files, 14-18 um wide, about 200 um mean length (90-360); interstomatal 36-80 um |
| Wall sinuosity | Festuca long cells "markedly sinuous" (Watson et al.); no measured amplitude found | amplitude 1.2 to 2.6 um, wavelength 9-13 um, second harmonic: UNVERIFIED |
| Short cells | single silica cells over the veins on the upper surface (Dani and Kovacs 2011); size not measured | 10 um silica cells, one per 150 um per costal file |
| Stomatal complex | upper surface 24-37 x 13-18 um (Dani and Kovacs 2011); stomata 39-51 um long in Festuca (Watson et al.) | 38 x 16 um complex, guard cells 32 um |
| Pore, guard cell | pore length 0.44 x and width 0.13 x guard-cell length; guard cell 3.2 um wide at the centre when open (Nunes et al. 2022, Quant. Plant Biol. 3:e6, Brachypodium) | pore 14 x 2.5 um, guard cells 3.2 um wide at the centre, dumbbell ends 5.6 um |
| Stomatal density, upper | 32-94 /mm2 (*F. pratensis*, Dani and Kovacs 2011); wheat 46-64 and 61-90 /mm2 (Mohammady et al., Wheat Inf. Serv.; Faralli et al. 2019, Front. Plant Sci. 10:492) | **72 /mm2** |
| Stomatal files | upper surface: 2-4 files flanking the bulliform cells (Dani and Kovacs 2011) | 2 per furrow, one each side |
| Prickle hairs | upper surface 27-62 x 10-26 um, 8-100 /mm2 (Dani and Kovacs 2011) | 30-60 um long, 10-16 um base, 40 degree lean towards the tip, **16.5 /mm2** |
| Microhairs, macrohairs | microhairs absent in Festuca (Watson et al.); a few macrohairs in Brachypodium (Nunes et al. 2023) | none |
| Epicuticular wax | platelets 0.3-0.7 um long, 0.3-0.5 um high (Wang et al. 2015, PLoS ONE 10:e0141239, wheat); classification by Barthlott et al. 1998 | roughness noise at 0.5 um only (no crystals) |
| Cuticle | 0.1-10 um, a general range, not specific to grass (Bi et al. 2017, BMC Plant Biol. 17:85) | not modelled as a layer |
| Optics | refractive index about 1.4 for hydrated walls (Jacquemoud and Baret 1990, Remote Sens. Environ. 34:75); green reflectance 10-15% and transmittance 5-15%, UNVERIFIED | albedo (0.040, 0.095, 0.038), transmittance (0.045, 0.120, 0.020), linear RGB |

## Design and why

All geometry and appearance come from one surface function h(u, v) on the blade, in micrometres (`src/epidermis.wgsl`). Two representations read it.

**Layout.** One vein period holds 21 cell files from a fixed template (costal, near-vein, long, stomatal, bulliform), with walls jittered, drifting and sinuous. Along each file:
- Long-cell end walls sit in 90 um slots, with a wall present at p = 0.25 and forced every fourth slot.
- Costal files have one silica cell per 150 um slot; prickles replace silica cells in the central costal file only.
- Stomata sit in 96 um slots, present at p = 0.9 and forced every fifth slot.

**Seeding.** Every discrete choice is `hash(seed, file id, slot index, stream)`. The file id is `vein period * 21 + file`, so a cell's identity is its integer lattice coordinate.

**Precision.** u is split into an integer anchor (the CPU picks it at the target) plus a small f32 remainder. Slot indices and wall phases therefore stay exact 192 mm from the blade base. The hero mesh's vertices are stored relative to the target stoma (the nested local frame of ARCHITECTURE.md section 5).

**CPU mirror.** `src/layout.rs` mirrors the discrete part of the layout on the CPU. It places the camera target on a real stoma and checks GPU against CPU.

**A. Mesh plus procedural shading (1 m to 40 mm, and the hero's far parts).**
- The blade is a circular-arc ribbon with a rounded 10 degree V-fold: 1600 x 48 quads (0.2 mm along, chord sag 0.02 um), two faces 200 um apart.
- Normals and albedo come from h, with each frequency band faded as it falls under a few pixels:
  - cell relief and tint between 3 and 9 um per pixel
  - prickles between 15 and 45
  - ribs between 60 and 200
  - pale vein stripes between 120 and 400
- Filtered-away normals widen the specular lobe (Toksvig-style).
- Rib shadows come from a 12-step march of the 1D rib profile.
- Pore darkening is area-filtered.
- Guard cells and prickles are folded into the height field as the top surfaces of their SDFs.

**B. Relief (below 40 mm).**
- The hero's top face becomes a shell above the surface: 40 um high, or 85% of the camera's height if lower, so it always stays between camera and surface.
- Each fragment ray-marches h in the blade's micrometre tangent frame:
  - a cheap pre-march against an analytic upper bound (ribs plus maximum cell and prickle height) with no cell lookups
  - then cone-bounded steps on the cells
  - guard cells (dumbbell tubes) and prickle hairs (round cones) as explicit SDF geometry
- An 18-step sun-shadow march follows.
- The same footprint fades apply. Guard cells sink and prickles shrink as they are filtered, identically in both representations, so the switch only changes parallax, occlusion and small-scale shadowing.

**Why relief on the mesh instead of a separate full-screen SDF pass:**
- Rasterization already gives coverage, the blade margin and depth against the rest of the scene.
- The march starts at most 40 um above the surface, so it never walks empty space.

**Why 40 mm:**
- At 1080p one pixel covers 27 um there, about the height of the tallest relief (24 um ribs, prickles up to 40 um). Parallax and self-occlusion are therefore under about one pixel.
- Measured: the switch is invisible down to 25 mm and obvious from 4 mm.

**Lighting.**
- Sun: wrapped diffuse, GGX cuticle specular, sky ambient with groove occlusion.
- Translucency: light from the far side of the blade scaled by the leaf transmittance (visible on the backlit background blades).
- Mesophyll mottling at 9 and 23 um modulates the albedo, standing in for chloroplast-rich cells seen through the clear epidermis.

**Microscope option** (`--microscope`, blended in below 100 um, and in two closeups): brightfield transmitted light.
- clear epidermal cells
- thin dark walls
- steep flanks darkened (light refracted out of the aperture)
- granular chloroplasts in the guard cells
- a bright pore
- defocused green mesophyll
- shallow depth of field from a 40-tap gather in post

**Camera:** logarithmic path, distance 10^(-5t) m over 20 s (1200 frames). It turns from 30 degrees above the horizon to near-normal and swings 25 degrees in azimuth. The last decade drifts from the pore centre onto one guard cell. Reversed-Z infinite projection, near plane at 3% of distance.

## Results (2026-12-10)

Setup:
- RTX 4070 SUPER, driver 580.178.04, Vulkan, wgpu 31, 1920x1080.
- Timings run under `tools/gpu-lock`, with nvidia-smi sampled every 100 ms.
- An untimed, adaptive "heater" compute pass of about 3 ms precedes every frame to keep the GPU in P0. Without it, only 91 of 240 quick-mode frames ran at full clock (P5, 450 to 750 MHz).
- Each frame is rendered 3 times; the reported time is the minimum of repeats 2 and 3. Only frames whose nearest clock sample is P0 at 2,500 MHz or more are counted.
- Load average 6 to 50 from unrelated work; the desktop (four monitors) was in use.

### GPU time along the zoom (whole frame: scene + post)

| Run | Full-clock frames | p50 | p95 | p99 | max |
|---|---|---|---|---|---|
| Shading only (no relief) | 1200 / 1200 | 1.11 ms | 1.48 | 1.50 | 1.51 |
| Relief below 40 mm (default) | 1115 / 1200 | 4.76 ms | 7.44 | **7.70** | 7.79 |
| Relief + microscope look | 1200 / 1200 | 4.70 ms | 7.43 | 7.71 | 7.83 |

Median clock 2,835 MHz in all three runs.

Per decade of distance (relief run, p50 / max, ms):

| 1 m | 10 cm | 1 cm | 1 mm | 100 um | 10 um |
|---|---|---|---|---|---|
| 0.18 / 0.18 | 0.18 / 0.77 | 2.67 / 6.87 | 6.83 / 7.79 | 4.87 / 5.57 | 4.80 / 4.98 |

- The peak is at 1 to 2 mm: the whole screen is relief, the view is oblique (long marches), and many costal-zone pixels evaluate prickle SDFs.
- Post (DOF + tone map) is at most 0.34 ms.
- The microscope look costs nothing extra: the march dominates.
- Closeups were rendered under the shared lock, so their times are not clock-verified. Even so, an oblique view across prickles took about 14 ms: a near-grazing relief march is the worst case and is not on the zoom path.

### Visual continuity of the handoff

At each candidate distance, the same frame is rendered with shading and with relief; the difference between the two is the switch. The baseline is one frame of camera motion (1/60 s of the 20 s zoom) in the same representation. Three measures are reported: mean absolute difference per pixel (0-255), PSNR, and a low-pass version (8x8 block means). The low-pass version separates brightness or colour pops from fine texture that simply moves.

| Switch at | Switch MAD (low-pass) | Motion MAD (low-pass) | Switch PSNR | Pixels > 8/255 | Relief main-pass cost |
|---|---|---|---|---|---|
| 100 mm | 0.08 (0.02) | 3.13 (1.73) | 48.1 dB | 0.3% | 0.21 vs 0.16 ms shaded |
| 50 mm | 0.20 (0.06) | 3.11 (1.63) | 42.7 dB | 0.8% | 0.47 vs 0.21 |
| 25 mm | 0.52 (0.24) | 2.77 (1.45) | 35.6 dB | 1.6% | 1.00 vs 0.25 |
| 12 mm | 1.39 (0.91) | 2.94 (1.80) | 30.5 dB | 3.7% | 2.04 vs 0.42 |
| 4 mm | 13.0 (5.17) | 12.8 (3.32) | 20.1 dB | 42% | 6.01 vs 1.18 |
| 1 mm | 31.4 (17.9) | 22.8 (9.61) | 15.3 dB | 83% | 6.75 vs 1.16 |

- **At 25 mm or farther,** the switch is 6 to 70 times smaller than one frame of motion (low-pass): invisible.
- **At 4 mm or closer,** it is larger than the motion. This difference is real geometry (24 um ribs and their shadows, prickles), not an error, so a normal map cannot stand in for it there.
- **Default 40 mm.** In the recorded 20 s zoom the frame-to-frame change at the handoff is 3.06, against a local median of 3.06: no pop (`140-s8-chart-pop.png`).
- **The real continuity problem is elsewhere.** Between about 10 mm and 0.1 mm the frame-to-frame change rises smoothly to about 25. The cause is shimmer of sub-pixel cell walls and stomata under one sample per pixel, not a handoff. Widening wall grooves to the pixel footprint reduced it only slightly (peak 27.4 to 25.0).

### Determinism

- **GPU and CPU make identical cell decisions** at all 1,048,576 points of a 1024x1024 grid (0.37 um spacing) around the target: same cell key, kind and file. An earlier version without the second wall harmonic had 2 mismatches, both exactly on walls.
- **Same image every time:** rendering the same frame twice gives byte-identical images (FNV-64 `f289566e70f63125` for this build).
- **Measured densities:** stomata 72 /mm2, prickles 16.5 /mm2. Cell kinds by area: 67% long, 14% costal, 9% bulliform, 6% interstomatal, 3% stomatal complex, 1% silica.

## Realism against real micrographs (no photos were used as textures)

**What reads right:**
- Parallel files of long cells with sinuous walls, straight-walled narrow costal files over the veins, rows of dumbbell-shaped guard cells beside the furrows, and scattered prickle hairs leaning towards the tip.
- Proportions match the table above.
- The brightfield microscope look (`140-s8-cells-microscope.jpg`) is the closest to a real epidermal peel.

**The gaps:**
- **Surface.** SEM images of fescue and wheat leaves show the whole surface crusted with wax platelets; ours is smooth plastic with only a roughness change. Real adaxial walls are often hidden under the cuticle, showing as faint lines; ours are crisp grooves.
- **Wall shape.** Our sinuous walls are too regular: one wavelength per wall, near-sinusoidal. Real lobes vary in amplitude and shape along a single wall and between neighbours, and some are Omega-shaped.
- **Stomata.** Real Pooideae guard cells sit lower, partly overhung by subsidiary cells, papillae or wax, and the pore is barely visible from above. Ours sit fully exposed with a wide, black pore. Our subsidiary cells are a rectangular "tray" instead of the low triangular or dome-shaped cells seen in micrographs.
- **Colour and light.** At cell scale in reflected light, the epidermis is clear and glassy, and the green is mesophyll seen through it with depth and subsurface scattering; epidermal cells also act as small lenses. Ours is an opaque green surface with a mottling multiplier: no refraction, no lensing, no subsurface transport. The 30 to 300 um frames are where this shows most.
- **Microscope look.** Real brightfield shows refraction halos at walls, nuclei, and optical sectioning (out-of-focus layers really blur). Ours blurs a single surface in post and fakes the mesophyll as a noise layer.
- **Missing structures:**
  - cuticle as a layer
  - wax crystals as geometry
  - papillae
  - macrohairs
  - prickles on the blade margin
  - veins that converge and end towards the tip
  - any detail on the abaxial face (normal-mapped only)
- **Uncited numbers:** blade thickness, rib height and wall amplitude are guesses (marked UNVERIFIED above).

## Limits of this test

- One hero blade, a fixed path, and one target. The background is about 1,200 simple ribbon blades and a procedural ground, with no atmosphere, GI or shadows between blades.
- 7.7 ms is this scene alone, not the engine. At the Dive's 1 mm point the hero fills the screen, so little else is drawn, but atmosphere, lighting and post still need their slices.
- Prickles are filtered by shrinking them between 45 and 15 um per pixel. That is pop-free but is not true coverage filtering; a prickle grows slightly faster than the zoom.
- One sample per pixel without temporal accumulation. The shimmer between 10 mm and 0.1 mm needs TAA, supersampling of the march, or better prefiltering of walls and pores.
- Relief uses a locally flat tangent frame per fragment on a mesh with 0.2 mm facets. Facet kinks of 0.17 degrees are invisible here but would matter on a strongly curled blade.
- The video run and closeups used the shared lock with one repeat; their GPU times are not reported as measurements.
- Earlier correctness renders in this session (before the coordinator's rule change) ran without any GPU lock. All timings reported here came from runs under the exclusive lock.

## Verdict

**Feasible, with a measured handoff that is invisible: keep the two-representation design.**
- Mesh with prefiltered procedural shading down to about 40 mm.
- Relief march with SDF stomata and prickles below that.
- All from one integer-seeded surface function.

**Not yet within a realistic share of the frame budget.** Relief peaks at 7.6 ms (main pass) at 1 to 2 mm. The B5/B6 slice should probably be about 3 ms. Paths, in order of expected gain:
1. Half-resolution march with depth-aware upsampling (cells are about 10 px across at the peak).
2. A GPU-generated per-tile max-height pyramid instead of the analytic bound, so marches start at the cell tops.
3. Cheaper `cell_at`: wall positions and slot boundaries cached per file and tile instead of re-hashed every step.
4. Switching relief per pixel by footprint instead of per frame.
5. Temporal reuse, which also fixes the shimmer.

**Realism.** The 1-10 mm and microscope views are convincing as a first pass. The SEM-like 30-300 um views look like plastic. The next step there is wax crystals and a translucent epidermis (subsurface or refraction).
