# Airborne snow, field cues and remaining work

[Li, Guala and Hong (2024)](https://www.cambridge.org/core/journals/journal-of-fluid-mechanics/article/field-investigation-of-3d-snow-settling-dynamics-under-weak-atmospheric-turbulence/633463778F8CAB2E60EFB3D8AA33B1A5)
track three-dimensional settling of natural snow. Shape affects lateral
motion as well as fall speed. Give aggregates a broad flutter envelope and
compact graupel a narrower, faster descent. [Rasmussen et al. (1999)](https://journals.ametsoc.org/view/journals/apme/38/10/1520-0450_1999_038_1542_teosru_2.0.co_2.xml)
show that equal liquid-equivalent rates can have very different visibility.
Let wet and rimed snow obscure the background less at equal mass flux.
The four presets in apps/stw/src/snowfall.rs are qualitative proxies.
Temperature alone cannot diagnose riming, so graupel is explicit.

Reviewed Davlat Tursunov's [Snow Falling on Trees](https://www.pexels.com/video/snow-falling-on-trees-6415315/)
at 2.00, 2.12 and 2.48 seconds (25 fps, evaluation only). Many small
flakes read against the dark canopy. Very few large nearby flakes appear
soft. Snow-covered surfaces have low flake contrast. Background trunks
fade gradually. This motivates a depth-tested field, varying projected
footprint, energy compensation for motion blur and distance-dependent
extinction. The first pass in winter-02-forest was too luminous under
overcast. Use the existing cloud optical depths to attenuate the direct
component. The overcast ground still appears warmer than this reference.

The three streamer modes move with mean wind. Each line integral uses a
midpoint cosine times sinc of half the phase change. The modulation is
bounded below by 0.115, even if all three modes align. Mixing phase
vectors across overlapping time windows needs both direction and
amplitude, otherwise near-cancellation can cause a visible jump. This
models optical structure in a squall. It does not lift deposited snow.

Next tests should compare tracked particle velocities and visibility
against measured storms, check an eight-second recycle boundary and
returning camera, and evaluate canopy shelter, terrain impacts, water
occlusion, deflection around obstacles, velocity changes and altitude
cutoff. The current shutter models particle velocity only. The pass
has no view of the mass budget or terrain wetness.
