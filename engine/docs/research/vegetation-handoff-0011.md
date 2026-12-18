# Shore vegetation handoff study

The test path is layers/trees-broadleaf/shore.path.toml. Fixed start and
end holds separate camera motion from temporal noise. Use the same exposure,
wind, lens and cloud preset for each arm. Run layers/trees-broadleaf/tools/shore_score.py
on the encoded 1280 by 720 captures. Treat these as screening metrics.
Compression, changing exposure and animated foliage all affect them.

## Findings

- The 256 by 256 height grid with 256 finest units per sample has about
  59 m of reliable reach here after anchor offset. Drawing to 90 m clamped
  the furthest roots to edge heights. The short-term 54 m cap still needs
  a per-cell bound in other latitudes and during high-speed motion.
- Geometry sampled ecology at the site. The canopy separately perturbed
  that site in moving anchor coordinates. A second discrepancy appeared on
  mixed ground. At 10% occupied sites and ten projected intersections in
  a full meadow, thinning the population gives 1 - exp(-1), about 63%
  coverage. Thinning the rendered meadow gives only 10%.
- Comparing grove-04, 06 and 08 isolated the warm fringe. A branch and
  the distant meadow can share a derivative quad. A terrain normal read
  keeps that meadow from taking on the silhouette's apparent slope.
- The [reference photograph](https://www.parkcityhikes.com/post/lake-blanche)
  shows a low green margin broken by exposed slabs. Compare hue and
  clumping only. This is a different camera and time of day.

## Remaining tests

Grove-21 showed why a material correction that helps the rim can still
make the steep meadow worse. Sweep the blade LOD at fixed time and fixed
exposure with the same subpixel offsets. Compare luminance, visible cover,
and motion-compensated residuals across the transition.

For trees, the 1-in-3 and 1-in-10 card sets are not nested. A first test
would keep a stable integer rank, grow retained sprays while shrinking
departing ones, and keep summed projected area as close as possible.
Measure geometry cost and silhouette change on both sides of each threshold.
See [Stochastic Pruning](https://graphics.pixar.com/library/StochasticPruning/paper.pdf)
and [Hashed Alpha Testing](https://research.nvidia.com/labs/rtr/publication/wyman2017hashed/).
The current change addresses the small-tree distance gap. It does not
implement this proposed card morph.
