---
id: atmosphere-0011
layer: atmosphere
title: "Re-measure the RGB colour matrix on the layered model; maritime aerosol over the sea"
status: open
owner:
branch:
claimed_at:
depends: [atmosphere-0006]
metric: atmosphere.sky_radiance_rmse
---

## Goal

Two items from the lead's note on atmosphere-0006 that it did not do:

1. Re-fit and re-measure the 3x3 colour matrix (atmosphere-0009 measured u'v' -0.003 from it on the exponential model) on the layered density profile.
2. Decide whether open water needs a maritime aerosol (OPAC maritime clean) instead of continental clean, and measure it against libRadtran over the sea.

## Context

`sky-bench spectral` runs the model at 81 wavelengths with per-wavelength coefficients from `derive_params.py`, on the single-exponential profiles (`natural_present_slc_exponential`). The layered profile's aerosol shape varies with wavelength, so item 1 needs `derive_profile.py` run per wavelength (81 uvspec runs, minutes) and a per-wavelength `DensityProfile` in the spectral path. Item 2 changes `AtmosphereParams` per region, which is a world change (determinism hash): it needs the weather/ocean layers' agreement on where "over the sea" begins.

## Acceptance criteria

- Colour matrix fitted and its u'v' and luminance effect reported on the layered model; ship it only with an ADR if it changes the contract's colour convention.
- Maritime: libRadtran sky dome over the sea (OPAC maritime clean) vs the engine with continental and with maritime aerosol; a recommendation with numbers.
