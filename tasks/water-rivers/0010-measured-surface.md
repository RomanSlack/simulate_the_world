---
id: water-rivers-0010
layer: water-rivers
title: Measured creek surface (slope variance, whitewater, water colour) replacing the 0004 placeholders
status: claimed
owner: claude-agent-rivers
branch: water-rivers/0010-measured-surface
claimed_at: 2026-12-12
depends: [water-rivers-0009]
metric: rivers/placeholder_count
---

## Goal

Replace the three UNMEASURED placeholders in `rivers.slang` with sourced models:

- the slope variance budget (0.004 + 0.03 Fr^2) and the standing-wave and turbulence amplitudes;
- the foam onset (v^3 / d against an arbitrary constant);
- the alpine-tarn optics stand-in (Kd and rrs of a clear lake).

Do this without new cost or shimmer.

## Context

The literature pass is in `docs/research/creek-surface-optics.md` (2026-12-12). It gives:

- **Slope:** stationary waves at l0 = 2 pi D F0^2 / (1 + F0^2 / 3), from Muraro 2021. The rms slope along the flow is about (sigma/D)(1 + F0^2/3) / F0^2, with sigma/D 0.01 to 0.02 (Horoshenkov 2013, Dolcetti 2016).
- **Whitewater:** onset at the energy dissipation rate eD = g S U of about 0.02 W/kg (Ulseth 2019). Coverage comes from the Dufficy 2024 step-pool data. Foam albedo is about 0.36 to 0.4.
- **Optics:** late-June Big Cottonwood turbidity has a median of 3.3 NTU (Water Quality Portal). That gives Kd about 0.84 / 0.43 / 0.68 per m and rrs about 0.009 / 0.023 / 0.012 per sr at 450 / 550 / 650 nm.

## Acceptance

- No `UNMEASURED` placeholder left in `rivers.slang`; every constant cites its source in a comment or in the README.
- Bank-view `water.rivers` p99 is at most 0.2 ms (L40S).
- Pan shimmer: d2 on water within noise of 0009, on both the 40 degree pan and the grazing pan.
- A/B stills (bank, above, owner) are in the gallery.
- The first pod session includes the grazing-angle shimmer pan of the 0009 footprint (lead request).
