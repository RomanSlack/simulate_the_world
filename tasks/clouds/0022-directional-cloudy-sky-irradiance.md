---
id: clouds-0022
layer: clouds
title: Directional and regional cloudy sky irradiance (step two of clouds.sky)
status: open
owner:
branch:
claimed_at:
depends: [clouds-0016]
metric: shaded/sunlit ground ratio vs a cloud bank's side, owner view and 20 km terrain
---

## Goal

clouds-0016 added `clouds.sky`: one camera-centred, per-channel ratio of cloudy over clear sky irradiance (`CloudState::sky_ratio`) that scales `e_sky`. It has two limits:

- **One ratio for everything in view.** Terrain 20 km away gets the camera's sky. Under a cloud field that ends over the valley, the ranges get the wrong fill.
- **No directional shape.** A cumulus bank on one side brightens every normal alike. In reality it lights the faces turned towards it.

## Approach (pick one, measure)

1. **SH9 scaled per band.** Project the same `sky_main` march (256 directions, 8 pieces each) onto SH9 instead of summing it, and publish the cloudy SH9. The engine's `sh9::irradiance` then gives the right irradiance per normal. Consumers that take a scalar `sky_w` need the per-normal form, or keep using the ratio at `up`.
2. **Coarse per-region ratio.** March from a few points on a grid around the camera (for example 3 x 3 at 10 km) and interpolate the ratio by ground position in the resolve.

## Acceptance

- Owner view at 21:00: the shaded/sunlit ratio stays inside 10 to 20% (Berg et al. 2011; clouds-0016 measured 14.2%).
- A synthetic one-sided cloud bank: the faces turned towards it get measurably more fill than the faces turned away.
- clouds.sky stays under 0.1 ms p99.
