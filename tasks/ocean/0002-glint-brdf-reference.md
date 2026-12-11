---
id: ocean-0002
layer: ocean
title: "Water BRDF (Cox-Munk glint, Fresnel, slope budget) on CPU and GPU, with the glint physics test"
status: claimed
owner: claude-agent-ocean
branch:
claimed_at: 2026-12-10
depends: [ocean-0001]
metric: ocean.glint_radiance_err
---

## Goal

Implement the shared `water_surface` BRDF (Cox-Munk anisotropic slope distribution, Fresnel for a given refractive index, Smith shadowing, `slope_variance_total`, `sigma2_brdf = total - resolved`) as a CPU reference in `stw-ocean` and as a Slang function, and measure it against the analytic Cox-Munk glint formula.

## Context

Ocean spec, Decision 4 and Metrics. Glint reflectance factor rho_g = pi rho(omega) p / (4 cos theta_s cos theta_v cos^4 beta); the spec computes 0.19 at W = 7 m/s and 0.54 at W = 2 m/s with sun and view at 30 deg. Pixel footprints at 700 km are about 750 m, so the test integrates the formula over each footprint.

## Acceptance criteria

- CPU and Slang implementations agree within 1e-3 relative on 10^6 random (wind, n, l, v) samples (GPU read-back).
- `bench/scenes/ocean/glint-700km`: camera at 700 km, nadir, uniform synthetic wind; W = 2, 7, 12 m/s; sun zenith 10, 30, 60 deg; wind up-sun, cross-sun and diagonal. Surface-leaving glint radiance (atmosphere off, direct sun) vs numerical integration of Cox-Munk over each footprint: **mean error <= 2%, p95 <= 5% over glint pixels**.
- Hemispherical albedo of the BRDF at n = 1.3395 vs the Fresnel-weighted analytic integral within 0.002 (energy check; the full `ocean.albedo_err` comes with ocean-0003).
- Unit test: `sigma2_brdf >= 0` for every resolved-variance input the spectrum code can produce.
- Every attempt logged to `layers/ocean/experiments.jsonl`. No em-dashes.
