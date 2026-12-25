# ADR 0117: Measured optics, and satellite bands converted to colour once

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** materials (owner of the table and the matrix), terrain, geology, trees-conifer, trees-broadleaf, shrubs, grass, ecology, water-rivers

## Context

ADR 0034 made every channel an effective reflectance under the CIE observer and left step 3 open: check whether satellite bands can be read as those channels, tolerance 3%. They cannot for plants. Over 568 leaf spectra, reading MODIS bands 1, 4 and 3 as linear red, green and blue makes red 18% low and green 19% high; over 399 NEON tree canopies 19% and 19% (`docs/research/measured-optics.md`). Rock and soil are within 4%, snow within 1%.

Three layers had begun to correct this on their own, one with a matrix that turned grey violet, and leaf colours were typed in by hand per layer, most with a green to red ratio of 1.75 to 2.7 where measured leaves have 1.2 to 1.6.

## Decision

1. `docs/research/measured-optics.md` (generated from spectra by `layers/materials/tools/measured_optics.py`) is the reference for reflectance and transmittance. A layer that departs from it says why next to the constant. The same values are constants in `stw_materials::measured` and `measured.slang`.
2. Data in satellite bands is converted with `bands_to_rgb` (`stw_materials::bands`, `bands.slang`) **once, where it is read**. Terrain converts its albedo in `terrain.slang` (ADR 0104, lane slopes), so `surface_ldr` and everything after it is colour. Geology then converts its rock end members when it loads them; the two must land together, because the resolve splits one by the other. Data files stay in bands: they are measurements and need no rebuild.
3. Code that compares colour with thresholds or tables in band space uses `rgb_to_bands`, or converts its table.
4. The matrix rows sum to 1, so a grey surface stays grey.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep bands as colour | fails ADR 0034's own 3% rule by a factor of 6 for plants |
| Matrix fitted to NEON tree canopies only | best for trees, but row sums 1.04 / 0.98 / 1.09 tint rock and snow |
| Rebuild the albedo pages in colour | same result for a full data rebuild, and the pages stop being comparable to the satellite |
| Spectral rendering | exact, and later: three channels already hold single-surface colour to about 3% |

## Consequences

Plants lose their emerald cast at the source. Fudge factors that hid it (`NEEDLE_CALIB`, `NEEDLE_LIT`) must be fitted again after the switch. Reading a page anywhere else without the matrix is a bug once terrain converts. The conifer canopy end member (geology slot 0) stays in bands until the stand gives its crowns their own hue: converted alone it turned crowns brown at vv014.

## How we would know we were wrong

A measured surface of this landscape whose converted colour is more than 5% off in any channel, or a photo with a grey card in which vegetation under known light sits closer to the unconverted bands.
