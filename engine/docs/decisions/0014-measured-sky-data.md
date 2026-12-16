# ADR 0014: Measured Sun, Moon and sky data, the Moon-map line, and licences of celestial sources

**Status:** Proposed (lead decisions of 2026-12-11 incorporated: facts clause provisional, items 4 to 7)
**Date:** 2026-12-11
**Affects:** `celestial`, `data-pipeline`, `bench` (references), the ADR 0003 allowed-data list

## Context

ADR 0003 (Proposed) allows "measured observations of Earth" as runtime inputs. On 2026-12-10 its Decision line was edited in place to add "and of the sky seen from it (star catalogs, solar spectra, lunar topography and albedo, planetary ephemerides)". That edit has no reasoning of its own, does not say where a lunar map stops being data and starts being a texture, and does not cover analytic theories (coefficient tables) at all. The `celestial` layer already ships or plans these inputs (licence evidence for each in `layers/celestial/README.md`, dataset table, checked 2026-12-11):

| Input | Kind | What the engine does with it |
|---|---|---|
| VSOP87D Earth (IMCCE), ELP/MPP02 Moon (Chapront and Francou 2003) | analytic theory: coefficients fitted to observations and numerical integrations | evaluated per frame for Sun and Moon positions (generated Rust tables, 621 and 849 terms) |
| JPL DE440/DE441 | numerically integrated ephemeris (Chebyshev segments) | test reference (Horizons), measured fallback for the Moon (celestial-0003) |
| TSIS-1 HSRS, Neckel and Labs 1994, CIE 1931, Bessell 1990 | calibrated spectra and radiometric tables | solar spectrum, limb darkening, colour, photometry |
| Hipparcos, Tycho-2, Gaia DR3 aggregate | point-source catalogues and an aggregated sky-brightness map in physical units | star splats and the Milky Way map |
| LOLA / SLDEM2015 elevation, LROC WAC Hapke-normalised reflectance | maps of another body | Moon relief and albedo (celestial-0006) |

Two facts forced this ADR now:
1. **The Moon is the one sky object where a "photograph used as a texture" is tempting.** The LROC WAC global mosaic and NASA's CGI Moon Kit look like albedo maps but are images with illumination, camera response and display processing baked in. ADR 0003 forbids image textures for Earth; nothing yet says the same for the Moon.
2. **The licence audit (celestial-0008) found the analytic theories are not cleanly licensed.** IMCCE's site notice says its FTP data "can be used as an example to illustrate documents if the source is clearly identified" and "any commercial or professional use is subject to authorization" (https://www.imcce.fr/mentions-legales). The VSOP87 README and the ELP/MPP02 distribution carry no licence. The repo already contains generated tables from both (and, until 2026-12-11, from Meeus' ELP-2000/82 abridgement). In contrast JPL states "The data provided on this site are considered public domain" (https://ssd.jpl.nasa.gov/faq.html).

## Decision

1. **Allowed as runtime inputs (extends ADR 0003):** measured or fitted physical descriptions of the Sun, the Moon, the planets and the stars, ingested through `pipeline/` or embedded as generated code by a committed script:
   - ephemerides: analytic theories (coefficient series) and numerically integrated ephemerides;
   - calibrated spectra, limb-darkening and photometric model tables;
   - catalogues of point sources (position, motion, magnitudes, colours);
   - aggregated sky-brightness maps, stored as physical quantities (summed flux or radiance per pixel, with the unit and passband stated);
   - maps of other bodies **only as calibrated physical quantities**: elevation in metres, or reflectance normalised to a stated photometric geometry at a stated wavelength (for example LROC WAC Hapke-normalised reflectance at 643 nm, Sato et al. 2014).
2. **The Moon-map line.** A map of another body is data only if all three hold: (a) every sample has a physical unit and a documented calibration; (b) illumination is removed (no shading, shadows or phase baked in), so the engine computes appearance from the data plus the current Sun direction; (c) it can be checked against an independent measurement (for albedo: disc-integrated irradiance vs ROLO; for relief: LOLA altimetry points). Forbidden: image mosaics in DN or display values, colour-processed or "enhanced" products, anything made for visualisation (NASA SVS CGI Moon Kit textures, LROC WAC global mosaic), and photographs of any sky object. Photographs remain evaluation-only under `bench/references/`.
3. **Mechanical check for (b):** the pipeline step that ingests a reflectance map reports the correlation between reflectance and the cosine of the incidence angle implied by the map's own source illumination (from LOLA slopes). |r| above 0.1 means shading is baked in and the map is rejected.
4. **Licence profiles are unchanged from ADR 0003** (`open`: public domain, CC0, CC BY; `research`: non-commercial or share-alike), with three additions:
   - **A generated table committed to git is redistribution.** It may be committed only if its source allows redistribution in the `open` profile. Otherwise the generator is committed, the table is generated into `$STW_DATA`, and the build uses the `research` profile.
   - **Coefficients of published analytic theories (VSOP87, ELP/MPP02) without a licence statement** are treated as `open` on the basis that numerical results of a physical theory are facts. **This "facts clause" is provisional** (lead decision, 2026-12-11): both generated tables stay in git for development, but no binary release may depend on it. Item 5 removes the dependency.
   - Every dataset row in a layer README states the licence with a link and the date checked, or says **blocking** in bold.
5. **Licence-clean ephemerides, required before any binary release:** task `celestial-0009` refits the Sun and Moon series to JPL DE440 (public domain by JPL's statement; NAIF permits redistribution of unmodified kernels): same argument structure, amplitudes fitted by least squares to DE440 over 1849 to 2150, so every committed number derives from public-domain data. When it lands, the facts clause is no longer needed for the ephemerides. **Result (2026-12-11, branch `celestial/0009-de440-refit`, in review):** the series were refitted with terms chosen from DE440 itself (frequency analysis, not ELP's term list) over the full DE440 span 1550 to 2650 rather than 1849 to 2150, because a 1849 to 2150 fit diverges by hundreds of arcseconds within 50 years of its ends. Against Horizons: Moon 0.52 arcsec (was 0.60), Sun 0.095 (was 0.13); `SkyState::compute` about 14% slower (26 to 31 us, limit 50). VSOP87D and ELP/MPP02 tables and generators left git. Remaining non-DE440 constants: the IERS 2010 / IAU 2006 argument polynomials used to name the identified terms (published standards, still under the facts clause).
6. **Owner options for the theory licences** (outward contact is the owner's call; agents do not contact data providers): (a) ask LTE, the laboratory that absorbed IMCCE in 2025, for an explicit open licence for VSOP87 and ELP/MPP02; (b) rely on `celestial-0009` alone; (c) take legal advice on the facts argument (US: Feist v. Rural, 1991; EU: the sui generis database right may still apply).
7. **Open-profile star source, to be verified, not assumed:** task `celestial-0010` checks US Naval Observatory catalogues (UCAC4, UCAC5, USNO-B1.0) and other US-government works, which may be public domain under 17 USC 105. Starting evidence, not yet a claim: the UCAC4 ReadMe has no licence statement ("comes free of charge", citation requested); data.gov's NASA-harvested records for UCAC4 and USNO-B1.0 list `https://www.usa.gov/government-works` as the licence, but that is catalogue metadata, not USNO's own statement. Known traps: UCAC4 merges third-party data (Hipparcos and Tycho-2 for bright stars, both CC BY-NC; APASS and 2MASS photometry), UCAC5 is reduced onto Gaia DR1 positions (Gaia licence is CC BY-NC), and USNO-B1.0 is measured from Schmidt survey plates whose own terms are unchecked. A catalogue counts as `open` only after its own statement (or USNO's) is found and every merged third-party column is either licensed open or dropped.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep ADR 0003's in-place amendment as the only rule | It names "lunar topography and albedo" with no test for baked illumination, so a display mosaic would pass. It also says nothing about generated coefficient tables, which is where the licence risk actually sits |
| Fully procedural sky: statistical star field (Besancon-style Galaxy model), procedural Moon craters | The constellations and the Moon's maria are recognised by anyone; a wrong sky over the real Salt Lake Valley is a visible failure, and the measured data are small (under 1 GB) |
| Allow Moon photographs as textures when the phase matches | Baked illumination is wrong at every other phase and libration; violates "code is the only authoring tool" the same way a satellite texture on terrain would |
| DE440 Chebyshev segments at runtime instead of analytic series | Measured in celestial-0003: exact (0.12 arcsec vs Horizons, the frame-convention floor) and cheaper per call, but 6 MB per 200 years, a fixed 1849 to 2150 span (DE440s; full DE440 is 114 MB for 1550 to 2650), and no answer at all outside it, where the time slider needs one. Kept as the fallback in item 5 |
| Admit non-commercial catalogues (Gaia, Hipparcos, Tycho-2) to `open` | Their licence (CC BY-NC 3.0 IGO) forbids commercial redistribution; the public repo and any build we publish must stay redistributable. They stay `research` until an open star source is found (layer README open question 2) |

## Consequences

- celestial-0006 can start: it must use PDS-archived LROC WAC Hapke reflectance and LOLA/SLDEM2015 elevation (public domain through PDS; LROC's own website products are copyrighted), never the website mosaics, and it must implement the check in item 3.
- The `open` profile currently has **no star source** (all three catalogues are CC BY-NC; Yale BSC5 is probably Yale copyright; SKY2000 has no statement). The night sky in `open` is blocked until `celestial-0010` confirms a public-domain or CC BY catalogue, or someone builds one from public-domain survey data.
- `celestial-0009` is a release blocker: no binary release while the Sun or Moon series depends on the provisional facts clause.
- Every new sky dataset needs a licence link and check date in its README row; reviewers reject rows that say only "freely available".

## How we would know we were wrong

- A celestial metric cannot pass in the `open` profile without a dataset this rule excludes (today: star photometry and astrometry have no open source). Then find or build an open source; do not widen the profile.
- The item 3 check rejects every available albedo map, or passes one that a blind comparison against a ROLO disc integral shows to carry shading (phase-curve error above 10% that disappears when the map is flattened).
- IMCCE (now LTE) or a court says theory coefficients are protected; then the provisional tables leave git at once, ahead of `celestial-0009` if it has not landed.
- `celestial-0009` cannot reach the current accuracy (0.6 arcsec Moon, 0.13 arcsec Sun vs Horizons) with a DE440 refit at similar cost; then the release plan needs the owner's option 6(a) or 6(c).
