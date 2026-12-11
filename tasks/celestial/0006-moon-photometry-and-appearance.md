---
id: celestial-0006
layer: celestial
title: Moon irradiance, orientation, albedo and relief maps, earthshine
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [celestial-0002, celestial-0008]
metric: celestial.moon_irradiance_err
---

## Goal

`moon_irradiance_toa`, `moon_orientation` (IAU WGCCRE, Archinal et al. 2018), `earthshine_irradiance`, and reduced LROC WAC normal-albedo and LOLA relief maps, so the Moon's disc is shaded from measured data with the right phase curve.

## Context

- Reflectance model: Hapke or Lommel-Seeliger with an opposition term, tuned only so the disc integral matches ROLO (Kieffer and Stone 2005). The full Moon must come out about 10x brighter than the quarter Moon, not 2x.
- Earthshine from Earth's phase seen from the Moon and apparent albedo 0.297 (Goode et al. 2001).
- Maps are calibrated physical quantities (albedo at a stated wavelength, elevation in metres), never photographs (ADR 0003 scope, celestial-0008).

## Acceptance criteria

- `celestial.moon_irradiance_err` <= 10% vs ROLO at 20 instants with phase angles 5 to 90 deg.
- Sub-observer libration point vs Horizons (observer quantity 14) within 0.1 deg.
- Earthshine-to-sunlit surface brightness ratio near new Moon within a factor 1.5 of 10^-4 (spec computation), with the formula documented.

## ADR 0014 outcome (pending)

celestial-0008 proposed ADR 0014 on 2026-12-11: Moon maps only as calibrated reflectance (stated wavelength and photometric normalisation) and elevation in metres, fetched from PDS (LROC website products are copyrighted), with a reflectance vs incidence-angle correlation check (|r| <= 0.1). The ROLO coefficients' licence is unresolved (AAS copyright on the article), so ROLO is evaluation-only until decided. Record the human decision on ADR 0014 here.
