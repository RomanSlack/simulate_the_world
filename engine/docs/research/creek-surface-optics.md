# Research note: creek surface statistics, whitewater, water colour, wet beds (water-rivers-0010)

Literature pass, 2026-12-12 (claude-agent-rivers, with a research sub-agent). Inputs for `rivers.slang`, replacing the 0004 placeholders. Conditions of interest: Big Cottonwood Creek near the canyon mouth, late June. The v1 model gives Q 5.8 m^3/s, width 8.7 m, mean depth 0.52 m, velocity 1.36 m/s, Fr 0.6 on a cobble plane-bed to step-pool channel. Big Cottonwood's gauge is USGS 10168500 (10168000 is Little Cottonwood).

## 1. Surface slope statistics

- **Horoshenkov et al. 2013**, JGR Earth Surface 118:1864 (https://eprints.whiterose.ac.uk/95111/).
  - Flume runs at depth D 40 to 100 mm, velocity 0.17 to 0.57 m/s, gravel D50 4.4 mm.
  - RMS surface elevation sigma 0.11 to 0.97 mm (Table 1).
  - Spatial correlation W(rho) = exp(-rho^2 / sigma_w^2) cos(2 pi rho / L0) (Eq. 4), with L0 0.07 to 0.30 m (Table 3).
  - sigma / D is 0.004 to 0.01 (as quoted by Nichols et al. 2016, JHR 54:516).
- **Dolcetti et al. 2016**, Phys. Fluids 28:105105 (https://eprints.whiterose.ac.uk/108067/).
  - Covers F 0.30 to 0.68, with sigma / D up to about 0.02.
  - The dominant pattern is stationary waves.
  - No clean sigma(F) relation was found.
- **Muraro et al. 2021**, JHR 59:1, Eq. 6: the stationary wavelength is l0 / D = 2 pi F0^2 / (1 + n F0^2), with n about 1/3 and F0 the Froude number based on surface velocity.
- **Derived here (not published).** Differentiating Eq. 4 twice gives mss_x = sigma^2 (k0^2 + 2 / sigma_w^2), so rms slope_x is about (sigma / D)(1 + n F0^2) / F0^2. It reproduces Dolcetti's condition 10 (0.062 predicted, 0.064 measured).
- **At BCC:** l0 about 1.35 m; sigma / D 0.01 to 0.02 gives sigma 5 to 10 mm, rms slope_x 0.024 to 0.047 and mss_x 6e-4 to 2.2e-3. Cross-flow mss is 0.5 to 1 times that (estimate).
- **Unresolved short waves and boils** add to this (probe spacing about 13 mm). A working total of 0.003 to 0.01 is UNVERIFIED.
- **Confidence:** the formula's form is medium; the magnitude is low, because lab beds are about a tenth of field scale and cobble beds are rougher.

## 2. Whitewater

- **Onset:** gas exchange turns bubble-mediated above an energy dissipation rate eD = g S U of about 0.02 m^2/s^3 (Ulseth et al. 2019, Nature Geoscience 12:259; the threshold value is UNVERIFIED against the full text). Note that the 0004 placeholder used v^3 / d, which is a different quantity.
- **Coverage:** Dufficy, Eaton and Moore 2024, Hydrol. Processes 38:e70003 (https://pmc.ncbi.nlm.nih.gov/articles/PMC11598200/), granitic step-pool and cascade reaches at S 0.066 to 0.16.
  - Whitewater fraction 0.5 to 0.94 of the surface.
  - In terms of eD: f is about 0.53 to 0.70 at eD 0.42 and 0.83 to 0.96 at eD 0.65.
- **Fit (ours, step-pool and cascade only):** f = 1 - exp(-(eD - 0.02) / 0.4). Plane-bed reaches with D / d84 > 3 are much lower, 0.05 to 0.25 (UNVERIFIED).
- **Pattern:** riffle lines at the stationary wavelength l0. Rollers and foam extend 4 to 6 jump heights below steps. Jump air content is about 25% (Valle and Pasternack 2006, JGR 111).
- **Albedo:** flat water 0.03 to 0.12, fully aerated 0.36 to 0.4 (Richards and Moore 2011, cited by Dufficy).
- **Local jumps:** aerated rollers form above a local Froude number of about 1.7 (Chow 1959, UNVERIFIED here).

## 3. Water colour

Water Quality Portal, Big Cottonwood Canyon stream sites (Utah DWQ, Salt Lake City):

| Quantity | May and June | Rest of year |
|---|---|---|
| Turbidity, median (p10 to p90) | 3.3 NTU (0.7 to 18), n = 89 | 0.6 to 1.1 NTU |
| TSS | 7 to 32 mg/L | about 5 mg/L |
| Total organic carbon | 1.6 mg/L | 0.8 mg/L |

Derived with Pope and Fry 1997 pure water and Kirk 1984 Kd at mu0 0.87. The derivation assumes CDOM a(440) 0.3 to 0.8 /m (S 0.016), bp 0.8 /m per NTU and bb / b 0.019, all UNVERIFIED:

| Case | Kd at 450 / 550 / 650 nm (1/m) | rrs below surface (1/sr) |
|---|---|---|
| Clear (0.7 NTU) | 0.38 / 0.19 / 0.47 | 0.004 / 0.009 / 0.003 |
| Typical late June (3.3 NTU) | 0.84 / 0.43 / 0.68 | 0.009 / 0.023 / 0.012 |
| High (15 NTU) | 2.2 / 1.3 / 1.4 | 0.019 / 0.045 / 0.038 |

Late June water is greener and brighter than the alpine-tarn stand-in used in 0004.

## 4. Wet beds

- Twomey, Bohren and Mergenthaler 1986 (Appl. Opt. 25:431) and Lekner and Dorf 1988 (Appl. Opt. 27:1278): the abstracts are qualitative only.
- **Reconstructed form:** A_w = (1 - a)(1 - abar) A / (1 - abar A), with a about 0.066 and abar = 1 - (1 - a) / n^2 about 0.47. Dry albedo 0.2 / 0.3 / 0.4 gives a wet / dry ratio of 0.54 / 0.57 / 0.61.
- **Use:** keep about 0.6 (range 0.5 to 0.7). Darker beds darken proportionally more. No measured granite or quartzite ratio was found.

## As used in the engine (water-rivers-0010)

The slope, whitewater and colour inputs above were set in the engine as follows:

- **sigma / D = 0.025 F.** This is a line through the flume ranges. The note's constant sigma / D would make the slope diverge as 1 / F^2 at low F, which the flume data do not show. With the line, rms slope = 0.025 (1 + F^2 / 3) / F, F clamped to 0.3 to 1. At F 0.6 this gives mss along the flow 2.2e-3. The total with the cross-flow part (0.75x) and the short-wave floor (0.001 per axis) is 5.8e-3, against the 0004 placeholder's 1.5e-2.
- **Whitewater.** The pattern threshold comes from measured quantiles of the shader's gradient noise (2e6 samples, sd 0.216), so the pattern's mean equals the modelled coverage.
- **Rrs conversion.** Below-surface rrs is converted to water-lakes' above-surface Rrs with Rrs = 0.52 rrs / (1 - 1.7 rrs) (Lee et al. 2002). k = Kd x mu0, with mu0 0.87.
