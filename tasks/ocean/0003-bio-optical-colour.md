---
id: ocean-0003
layer: ocean
title: "Bio-optical upwelling model from chlorophyll, tested against NOMAD in situ data"
status: claimed
owner: claude-agent-ocean
branch:
claimed_at: 2026-12-10
depends: [ocean-0001]
metric: ocean.rrs_vs_nomad
---

## Goal

Implement `water_upwelling`: remote-sensing reflectance from chlorophyll (Case-1 IOPs: pure water absorption from Pope and Fry 1997, pure seawater scattering from Morel 1974, phytoplankton and CDOM absorption and particle backscatter per Morel and Maritorena 2001, Rrs from u = bb / (a + bb) per Gordon et al. 1988 or Lee et al. 2002), with the Lee et al. 1999 shallow-water bottom term. Measure it against in situ data.

## Acceptance criteria

- CPU model plus an IOP lookup table usable from Slang (one fetch per pixel).
- `ocean.rrs_vs_nomad`: Rrs at 443, 547, 667 nm predicted from NOMAD in situ chlorophyll vs NOMAD Rrs on Case-1 stations: **median absolute percent difference <= 20% at 443 and 547, <= 50% at 667**.
- RGB vs spectral: the same model at 5 nm steps integrated to Rec.709 (the atmosphere colour convention) vs the 3-wavelength evaluation; report Delta u'v' for chlorophyll 0.03, 0.3 and 3 mg/m^3.
- `ocean.albedo_err` vs Jin et al. 2004 (with ocean-0002's BRDF): <= 0.005 absolute for sun zenith 0 to 80 deg, W 0 to 15 m/s.
- Reference tables (under 5 MB) in `bench/refs/public/ocean/` with the script and source versions. No em-dashes.
