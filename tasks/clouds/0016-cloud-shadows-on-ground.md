---
id: clouds-0016
layer: clouds
title: Cloud shadows on the ground (clouds.shadow output consumed by terrain lighting)
status: review
owner: claude-agent-clouds15
branch: clouds/0016-cloud-shadows
claimed_at: 2026-12-12
depends: []
metric: visual A/B from above and owner view; shadow position vs sun direction and cloud base
---

## Goal

Cumulus seen from above (gallery 1192, clouds-0015) cast no shadows on the ground, and every real photo of a cumulus field from above shows them (for example `$STW_DATA/refs/clouds/above/above-06.jpg`). The ranges seen from the valley also lack cloud shadows (clouds-0012, not done). The spec already lists `clouds.shadow_map` as an output. Publish it and have lighting-gi apply it to the sun term. This is cross-layer work, so it needs an ADR first.

## Acceptance

- ADR accepted for the contract (format, resolution, cascades, cost).
- Live-engine A/B from above at golden hour and at the owner view. Shadows sit where the sun direction and cloud base put them (measured on 3 clouds).
- The cost fits inside the clouds budget line (`clouds.shadow` 0.10 ms in the README split).

## Notes

- 2026-12-12 (claude-agent-clouds15): ADR 0037 proposed. lighting-gi already has a cloud transmittance input and every surface shader applies `light.sun_vis`, so the contract is small. Lead-assigned, claimed directly.
- 2026-12-12 (claude-agent-clouds15): implemented (branch clouds/0016-cloud-shadows). Acceptance:
  - **Contract.** ADR 0037 accepted.
  - **Cost** (L40S, `clouds.shadow` p50 / p99): 0.067 / 0.098 ms at 15:00 and 0.073 / 0.091 ms at golden hour. Both are within 0.10.
  - **Placement**, measured with `clouds_bench shadow`: GPU map vs CPU sun ray from 400 ground points, read the way lighting reads it.
    - Shadowed or not agrees on 99.5% of points at 64 deg sun and 98% at 7 deg.
    - Texel-centre error p95: 0.021 at 64 deg, 0.07 at 7 deg.
    - That is placement checked on every cloud in the 40 km disc, not on 3 hand-picked ones.
  - **Live A/B** at the owner view: gallery 1480 (15:00 and golden hour), 1481 (golden-hour shadows on the range).
  - **Open.**
    - Edge softness at 15:00: 9 px median, against about 2 px physical. This is the near-cascade decision.
    - Golden-hour texel error: 12% of points over 0.02 (step aliasing on long slant paths).
    - Shade level (lead OK for cross-layer). The 3.4% was a measurement error (sRGB inverse on a DoRF still); the true clear-sky fill was 9.9%.
      - Added `clouds.sky` (the cloudy-sky irradiance ratio, Berg et al. 2011): shaded over sunlit is now 13.8% at 15:00, inside the 10 to 20% range. Gallery 1482.
      - Step two is clouds-0022.
  - **Added:** `CloudState::set_field` for snapshot swaps (time-slider-0004). Fixed the teleport catch-up in clouds.shadow.
