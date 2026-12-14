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
