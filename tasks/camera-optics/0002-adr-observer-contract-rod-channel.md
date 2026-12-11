---
id: camera-optics-0002
layer: camera-optics
title: ADR: observer contract, rod channel in color.hdr alpha, observer state in bench paths
status: review
owner: claude-agent-adrs
branch: adr/placement-and-observer
claimed_at: 2026-12-11
depends: [camera-optics-0001]
metric: optics.scotopic_rgb_err
---

## Goal

Write and get accepted an ADR that fixes the observer contract across layers:
1. `color.hdr` alpha carries scotopic radiance (V'-weighted, times `pre_exposure`); layers with spectra write it exactly, the rest write `SCOTOPIC_FROM_REC709 . rgb`.
2. `pre_exposure` is computed by `camera-optics` (`0.0625 * 683 / L_adapt`) and written into `frame.uniforms`.
3. `color.display` (`Rgba8Unorm`, sRGB bytes) is the bench's scored image.
4. Bench path files name the observer and its state per golden frame (fixed state or `observer_replay_from`).

## Context

- `layers/camera-optics/README.md`, sections "The owner's question" (point 2) and "Determinism".
- Measured: rod signal from RGB is off by 0.4 to 8.4% for broadband spectra but 30% to 29x for narrowband light; the natural night sky is mostly airglow lines (celestial open question 4).
- Affects `render-core`, `atmosphere`, `celestial`, `clouds`, `materials`, `bench`: hence an ADR.

## Acceptance criteria

- ADR in `docs/decisions/` with status Proposed, alternatives (RGB-only estimate; a separate R16Float rod target; a 4-wavelength pipeline) and their costs in bandwidth.
- A unit test with an airglow-like spectrum (lines at 557.7, 589, 630 nm on a weak continuum) shows the exact rod channel within 1% and the RGB estimate's error recorded.
- `optics.scotopic_rgb_err` narrowband target (<= 5% through the rod channel) met on the test set.

## Result (2026-12-11, claude-agent-adrs)

[ADR 0013](../../docs/decisions/0013-observer-contract-and-rod-channel.md), Proposed. Points 2 to 4 of the goal are adopted as written. Point 1 is changed by measurement: the rod signal stays an RGB estimate in camera-optics, `color.hdr` alpha is reserved (no other use, no alpha-as-coverage blending, TAAU carries 4 channels), and the channel is switched on whole (rod light transport plus two rod reflectances per material) when a night golden path measures `optics.scotopic_rgb_err` above 0.1 log10.

Acceptance: test `photometry::tests::airglow_rod_channel` (lines at 557.7, 589.3, 630.0, 636.4 nm on a continuum, line ratios from Patat 2008). Exact channel stored as f16: 0.043% worst (criterion 1%: met). RGB estimate: 12.1% worst on an average night (lines 24% of V), up to 161% for lines only (recorded). Narrowband 5% through the rod channel: met for emitted light in every case, and for reflected light only with two-term materials and lines up to 50% of V (4.3%). Not met for one-term materials (6.7% average night, 45% lines only) or line-dominated skies with unusual ratios (12.5% at 82% of V).
