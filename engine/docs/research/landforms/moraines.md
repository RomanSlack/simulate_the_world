# Moraines from 32 m down to 1 m (form-moraines, 2026-12-25)

Code: `layers/terrain/src/landforms/moraines.rs`. Boulders, matrix, colour and mapped till: [till.md](../rocks/till.md) of rock-till; its numbers are used here, not measured again.
**M** measured on USGS 3DEP 1 m lidar tonight, **D** derived (the sum is shown), **E** estimate, **R** read in a source.

## What the lidar shows

20 windows of 192 to 320 m on till or on what looks like moraine in the hillshade: mouth of Bells Canyon (1,680 to 1,790 m), Neffs Canyon, and valleys south of Big Cottonwood Canyon (2,110 to 2,700 m). Only Bells and Neffs have mapped till polygons; the others are our reading of the hillshade. The mouth of Little Cottonwood is built over, so it was not used. "Relief" is what is left after a smooth cubic surface through the 32 m means.

| quantity | value | |
|---|---|---|
| relief at wavelengths of about 2.5, 5, 10, 20 m | geometric mean 0.014, 0.031, 0.066, 0.147 m; windows 0.74 to 1.29 times that | M, 16 fit windows |
| the same as slope | nearly equal in every octave, 3 to 6 parts in 100 | D: 2 pi x relief / wavelength |
| what is survey noise | two surveys of Bells (2013, 2023) agree on 0.009, 0.024, 0.05 to 0.10 and 0.10 to 0.20 m; noise 0.011, 0.016, 0.022, 0.020 m, taken out above | M |
| roughness against elevation | correlation 0.57 over 16 windows, 0.82 times the mean at 1,700 m, 1.16 at 2,600 m; the scatter left is a factor 1.2 | M |
| roughness against slope or mean curvature of a window | correlation 0.01 and 0.09: none | M |
| roughness against curvature inside a window | flat to strongly bent: 1.2 times at 5 m, 1.6 times at 20 m | M, 6 windows |
| direction of ridges | they follow the axis in which the coarse ground bends least (full second derivative, `twist` included): gradient energy across over along that axis is 1.15, 1.21, 1.40, 1.90 at 2.5, 5, 10, 20 m and 2.5 at 40 m; 1.0 to 1.1 where the ground is not bent. The fall alone says much less | M, 16 windows |
| small ridges over 0.3 m, ridged ground without big laterals | spacing 33 to 43 m (medians), p10 to p90 16 to 63 m; height 1.1 to 1.5 m, p10 to p90 0.4 to 6 m | M, 4 windows, profiles of 140 m |
| rough patches | local relief p90 over p10 about 2; as rough in hollows as on humps | M |
| lateral flanks | Bells: 29 to 33 degrees (median to upper quartile of the slope) | M, 2 windows; till.md has 30 to 34 for the steepest 20 m |

## Process and law

Creep rounds a ridge like heat spreads: h_t = k h_xx. A sharp crest between two slopes S has the radius sqrt(pi k t) / S after the time t. The Bells laterals have a radius of 11 m and S = 0.62 (32 degrees), so k t = 14.8 m2, and with 16,800 years k = 0.9 m2 per thousand years (**D**). [Hanks et al. 1984](https://agupubs.onlinelibrary.wiley.com/doi/10.1029/JB089iB07p05771) give 1.1 for the Lake Bonneville shoreline scarps (**R**, abstract only, unit garbled in the copy seen). The two agree.

- That much creep keeps exp(-k t (2 pi / L)^2) of a wave: 57% at 32 m, 10% at 16 m, nothing at 8 m (**D**). So the relief under about 15 m is **not** left by the ice. It is made again all the time by stones, roots, frost and animals. Its equal slope per octave fits that better than a smooth creep surface. This is why the generator has ridges and hummocks at 16 to 32 m and only mounds and rough ground below.
- The crest itself has lost S sqrt(4 k t / pi) = 2.7 m (**D**), and the stones of that layer stay behind. `d50` is therefore larger on convex ground: 0.22 m (area median of stones over 14.4 cm, **D** from the size law of till.md: 0.144 x 2^(1/1.6)), times 0.7 to 1.4 (**E**).

## Generator

`raw`: signed bumps, half hummock and half kettle, one per cell at levels 18, 19 and 20, drawn out along the axis of least bending (across over along at 2.5 to 20 m: 1.21, 1.41, 1.83, 2.10; at 40 m only 1.6); one mound per 4 m cell; gradient noise at 2, 1 and 0.5 m cells. 48 hashes, 12 square roots (7 are the same for a whole page). `raw_beside(.., half)` follows the rule of band-30-10 against double counting. `weight` is 1 on till, less on rock, over 36 degrees and within 2 m of the channel.
No boulders in the height: `talus.rs` draws them, and the lidar's ground filter took most of them out.

## Test windows

Margins set before the first look: factor 1.5 per window and wavelength, 1.25 over all windows, 4 degrees on slope quantiles 0.1 to 0.9.

1. First try, six test windows: **failed**, three of them 1.5 to 2.2 times too rough. The rule "0.72 below 1,850 m, 1 above 2,250 m" came from six windows and was wrong. Those six went into the fit.
2. Four new test windows, first look: over all windows 1.10, 0.97, 1.08, 1.12, one wavelength in one window and three slope quantiles outside.
3. Then the direction rule was changed and the heights set again, on the fit windows only. Second look at the same four, so no longer a blind test: 1.08, 0.96, 1.07, 1.09. **Misses, the same four:** Neffs arcs 1.52 at 2.5 m; its slopes 5.1 degrees too gentle at quantile 0.75 and 5.0 too steep at 0.9; Blanche mouth 5.9 too steep at 0.9. The smooth 32 m surface alone is already 3.5 and 1.9 degrees too steep at those two 0.9 quantiles. The test lists the misses by value.

Not covered:
- At 40 m wavelength ours has 0.7 to 1.0 of the relief of the test windows. What is missing is real ridges the 32 m means have flattened.
- **Long arcs.** The lidar has ridges 100 to 300 m long. Ours are pieces of 30 to 60 m; a place knows only its own cell, not where the ice front stood.
- Below 2 m nothing is measured: the noise carries the same slope per octave on (**E**).

## For every landform: the smooth coarse surface loses crests

Where a cubic surface goes through 32 m *means*, it is too low on crests and too high in hollows by (32^2 / 24) x curvature = 42.7 m2 x curvature (**D**). The lidar residue fits -34 to -63 m2, median -40 (**M**, 12 windows, correlation 0.15 to 0.57). Correcting that in the refinement sharpens all crests at once and costs no hash. It holds only if the level-18 heights are cell means, not point samples: not checked.

## Tried

- Ridge direction from the fall and its two curvatures: thin scratches where the fall turns quickly, though the octaves matched. Fading it there helped; the axis of the full second derivative replaced it.
- The same strong drawing out at levels 18, 19 and 20: streaks at 5 to 10 m (across over along 2.3 to 3.3, lidar 1.2 to 1.4).
- Rougher on humps than in hollows (stones on top, fines below): the lidar does not show it. Now rough where the big bumps are, up or down.
- Bump heights as the cube of a random number: too many lonely blobs, kurtosis 6 to 7 against 3.3 to 5.8. Now the square.
- Less relief over 29 degrees: seen inside windows, not between them. Taken out.
