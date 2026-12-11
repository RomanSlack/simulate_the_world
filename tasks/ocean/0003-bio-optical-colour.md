---
id: ocean-0003
layer: ocean
title: "Bio-optical upwelling model from chlorophyll, tested against NOMAD in situ data"
status: review
owner: claude-agent-ocean
branch: ocean/0002-0003-glint-and-colour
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

## Results (claude-agent-ocean, 2026-12-10)

- LUT: 128 texels (log10 chl -2 to 2), one `Rgba32Uint` fetch holding signed band Rrs and band k as f16. Deviation from the criterion: band Rrs instead of IOPs, because clear water is outside Rec.709 (negative red band) and IOPs cannot represent that; per-wavelength IOPs stay available on the CPU (`bio::iops`). CDOM uses Morel and Gentili 2009 instead of MM01 (MM01 gave 32.7% at 443).
- `ocean.rrs_vs_nomad` (2,134 stations, depth > 200 m): 19.7% at 443 (met), 21.6% at 547 (missed by 1.6 points), 67.9% at 667 (missed; NOMAD's 665 and 670 nm records disagree by about 2x, README open question 10). Held-out half: 20.0 / 22.7 / 68.2%.
- Delta u'v' spectral vs 680/550/440: 0.0053 / 0.0129 / 0.0058 at chl 0.03 / 0.3 / 3; vs 630/550/445: 0.0136 / 0.0164 / 0.0076; band LUT: 0 under the TSIS sun, 0.0086 / 0.0028 / 0.0026 under a 60 deg surface sun. Shallow water up to 0.027 (needs a 2D LUT, ocean-0005).
- `ocean.albedo_err`: within 0.005 to 50 deg; 0.0058 at 60, 0.0059 at 70, 0.013 at 80 deg (missed above 50 deg; the slope-space single-reflection albedo itself is about 0.011 below Jin's fit at 80 deg). Jin 2004 coefficients taken from the same fit in Jin et al. 2006 (GRL server unreachable).
- Reference tables: `bench/refs/public/ocean/rrs_reference.json` (Python twin output, Rust matches to 1e-9) and `nomad_case1.manifest.json`. The NOMAD subset itself is research-use data, so per the lead it lives at `$STW_DATA/refs/ocean/nomad_case1.csv` (120 KB, 2,134 rows, sha256 in the manifest, rebuilt bit-identically by `tools/nomad_eval.py --write-subset`). Scripts in `layers/ocean/tools/`; source sha256 in `src/tables.rs`.
