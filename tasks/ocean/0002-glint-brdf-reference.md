---
id: ocean-0002
layer: ocean
title: "Water BRDF (Cox-Munk glint, Fresnel, slope budget) on CPU and GPU, with the glint physics test"
status: review
owner: claude-agent-ocean
branch: ocean/0002-0003-glint-and-colour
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

## Results (claude-agent-ocean, 2026-12-10)

- CPU vs Slang (`tests/gpu.rs`), 10^6 samples: worst relative difference 6.2e-5 over the 717,419 samples above 1e-30; the other 282,581 are below 1e-29 on both sides. Met.
- `glint-700km`, 27 cases at 480 x 270, 4 x 4 f64 sub-samples per footprint: worst case mean 3.1e-4, worst case p95 9.2e-4. Met. Mostly a precision check: a 1.3 km nadir footprint (the context's 750 m assumed a narrower field of view) is tiny against the glint lobe. The 1920 x 1080 run was not done (GPU queue). Shadowing changes glint radiance by up to 1.9% p95 (W 12, sun 60 deg).
- Energy check: the single-scattering BRDF alone passes only to 40 deg (W 15) and 60 deg (W <= 5), worst -0.053 at 80 deg. With the energy compensation lobe (`compensation.rs`): worst 0.0011 over 0 to 80 deg, W 0 to 15 (`tests/physics.rs`, `ocean-bench albedo`). Met with compensation.
- `sigma2_brdf >= 0`: unit test over W 0.5 to 25, inverse wave age 0.84 to 5, k_cut 1e-3 to 1e4. Met, after amending Decision 4: the Elfouhaily spectrum exceeds Cox-Munk, so the resolved share is a fraction of Cox-Munk (README).
- Spec numbers corrected: 0.1935 at 7 m/s and 0.5605 at 2 m/s (the spec used normal-incidence Fresnel).
- Attempts: `layers/ocean/experiments.jsonl`.
