---
id: water-rivers-0010
layer: water-rivers
title: Measured creek surface (slope variance, whitewater, water colour) replacing the 0004 placeholders
status: review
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

## Result (2026-12-12)

- **Placeholders:** none UNMEASURED left. UNVERIFIED parts (sigma/D line, short-wave floor, plane-bed factor, IOP split) are labelled in the README table.
- **Bank view:** `water.rivers` 0.142 ms p99 (L40S), unchanged.
- **40 degree pan:** d2 on water 1.015 (0009: 2.558).
- **Grazing pan:** creek d2 2.372 against 0009's 2.232 (+6%). Both rivers-off arms measured 1.58 to 1.62, i.e. 2% run to run. My guess is that the brighter water adds contrast, but this is not measured.
- **Fixed on the way:** per-pixel speckle from a varying scale on the km-sized plane coordinates (it was in 0004's standing waves too).
- **Open:** the BCC canyon mouth renders about 85% whitewater from the cited data. It needs a reference photo of the reach in late June before it is trusted.

## Whitewater rework (2026-12-12, branch water-rivers/0010-whitewater-field)

- **Done:**
  - product /2 with chainage and continuous standing-wave phase;
  - whitewater as a step-shaped local aeration fraction, drawn bimodal (three octaves) and far-field consistent;
  - two-phase advection replaced by shear-free chain advection, so there is no 8 s pop;
  - domain check and late-June flow stated (README log, research note section 5).
- **Numbers (L40S, run 4):**
  - water.rivers 0.191 ms p99 (slice 0.2);
  - 40 degree pan d2 water 0.788;
  - grazing creek d2 2.297 with ell (0009 2.232). The +6% grazing shimmer is now +3%.
- **Not done:** the look. Foam patches are hard-edged, flat white blobs. The reference shows soft streaky foam with internal texture, and translucent at the edges. Gallery 2156.
- **Soft foam (runs 5 to 8, gallery 2157):**
  - Foam is soft and translucent: an exp transfer with mean-keeping tables, and albedo 0.25 to 0.5 by cover. A prefiltered albedo weight keeps near and far within 2%.
  - Tails are lace on the fine octaves, falling back to a density streak where those octaves are unresolved.
  - Runs 5 to 7 drew the lace on the coarse octave from the 60 m view, which gave contour lines.
  - Run 8: water.rivers 0.196 ms p99, pan water d2 0.817, grazing ell 2.287 (+2.5% vs 0009).
  - Still open: crests are fairly regular bands across the channel.

