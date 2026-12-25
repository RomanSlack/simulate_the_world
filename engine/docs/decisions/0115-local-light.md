# ADR 0115: One pass for near-field sky visibility and bounce, one fit for light inside a stand

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `lighting-gi`, `grass`, `trees-broadleaf`, `shrubs`, `flowers`, `terrain`, `apps/stw`

## Context

Each plant layer darkened its own leaves with its own guess, and nothing drawn by one layer darkened or tinted what another drew. Plants looked pasted on. A CPU path tracer over explicit blades (`layers/lighting-gi/examples/canopy-ref.rs`) showed that the guesses were wrong in both directions: the grass base received 0.23 of the sun where the truth is 0.50 to 0.75 in an open stand (0.23 to 0.57 in a dense one), and light scattered more than once was missing. That missing light is 62% / 46% / 20% of the first scattering (red / green / blue) at the base and 24% / 18% / 8% near the tips: shade inside cured grass is warmer, not only darker.

## Decision

1. **`lighting.local`** runs on `color.hdr` after the surface resolve and before water and air. It gathers sky visibility and one bounce from the depth buffer with a visibility bitmask (Therrien et al. 2023), so thin blades let light pass behind them, and multiplies only the ambient part of each pixel. The bounce is this frame's own shaded colour, so it already knows the sun, cloud shadow and material.
2. **`color.hdr`.a between the resolve and `lighting.local`** is the ambient share of the pixel's luminance times how much of the near field is still missing from the layer's own shading, + 2 where a plant wrote the depth, however little of the pixel it covers. `lighting.local` sets it back to 1.
3. **`foliage_light.slang`** holds the mean sun, mean sky and all-orders gain at a height in a stand, fitted to the path tracer. Plant shaders use it where single blades are not resolved and hand the sun's part over to the contact rays where those resolve blades (`contact_share`). The sky's part stays with the fit at every distance: `lighting.local` sees only the front blades.
4. **Contact rays** in `lighting.sun` reach 240 px (3 m) instead of 40 px (2 m), one step per 5 px.

## Consequences

- Every new plant or rock layer gets contact darkening and bounce without code of its own, if it writes depth.
- Screen space: occluders off screen or hidden are missed. Horizons (`light.sky_vis`) keep everything beyond a few metres.
- Cost is reported in the layer README log.

## Alternatives

- Ray-traced probes or a voxel cone trace: correct off screen, but need all plant geometry in one structure. Not yet: the path is a shared cluster format for plants (`render-core`).
- Per-layer analytic occlusion only: cannot shade across layers.
