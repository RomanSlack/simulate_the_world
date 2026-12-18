# ADR 0068: Camera and vegetation in the valley shower

**Status:** Proposed
**Date:** 2026-12-13
**Affects:** apps/stw, grass and the Wasatch walking preset

## Context
At walking height the foreground looks uniformly yellow, with a grey veil across most of the ridge. The same view with a neutral camera loses contrast and keeps the uniformity.

## Decision
Test a dedicated camera response for the overcast walk. Integrate distant liquid precipitation across rain bands. Evaluate a shared field for local grass stature in placement and residual canopy, using existing inputs and no new layer contracts.

## Alternatives considered
Increasing saturation or sharpening alone cannot change the distribution of projected grass area.

## Consequences
Changing clump size also affects the ground it obscures. Check the close walk, distant view, snow emergence and frame time. Reference photos are evaluation only.

## Rejection criteria
Reject detached roots, a visible distance boundary, excessive rain flicker or a cost regression outside measurement noise.

## Trial details

Use the same patch field as the existing distant shrub mix in profiles 0 and 3. Test woody crowns in unoccupied grid samples, fading five of nine stems between 7 and 14 m and handing the remaining four to residual cover between 15 and 36 m. Use steady upper-level drift for three integrated shower bands so adjusting local wind cannot instantly move the entire rain field. See [measurements](../research/valley-rain-camera.md).

## Follow-up on the western shoulder

Keep an independent walk with a westward sightline. Compare the same windy foliage with and without the temporal filter. Consume cloud reset once per frame even when temporal AA is disabled. Restrict soil moisture to the exposed substrate and average both leaf faces at grazing incidence. These changes use the existing grass coverage channel. No new buffer or pass.

Fully covered blades resolve from their own sky and direct contributions before terrain unmixing. Reduce rock contribution on partially covered pixels in proportion to the exposed background. This avoids running foreground foliage through the rock model and keeps the existing G-buffer. It still approximates mixed pixels, since the two layers already share one colour sample.

## Projected cover

In the app resolve, reduce the projected thicket contribution over explicit ground cover in the 15 to 36 m transition. Keep it in areas without local cover. Apply the same result to wetness and litter. A projected stand cannot overwrite the foreground fraction of a pixel. This uses the existing grass.surface contract and does not add a pass. Check for sparse vegetation at the transition.
