---
id: celestial-0005
layer: celestial
title: Star catalogue extract and integrated-starlight (Milky Way) map, with a star-field preview
status: done
owner: claude-agent-sky2
branch: celestial/0004-0005-sun-and-stars
claimed_at: 2026-12-10
depends: [celestial-0002, celestial-0008]
metric: celestial.star_photometry_err
---

## Goal

Point sources for stars brighter than V = 8 and a cube map of all fainter catalogue starlight, both in the spec's radiometric convention, propagated to the simulation epoch. Produce a star-field preview for the gallery.

## Context

- Bright stars: Hipparcos (van Leeuwen 2007) for astrometry, V and B-V; Tycho-2 to fill V 7.3 to 8. Convert V and B-V (or BT, VT) to Rec.709 irradiance with a stated method (blackbody fit or a published colour-temperature relation), documented with its error.
- Faint starlight: Gaia DR3 HEALPix aggregate (server-side ADQL, no bulk download), or Tycho-2 aggregated if Gaia's licence is ShareAlike (spec open question 2). Measure the Tycho-only deficit against Gaia before choosing.
- No double counting: the map excludes every star drawn as a point.
- Check integrated-starlight sky brightness at the galactic poles and in the plane against Leinert et al. 1998.
- The CDS VizieR mirror returned "Page unavailable" on 2026-12-10; IMCCE and ESA archives are alternatives.

## Acceptance criteria

- Licence of every source recorded in the README dataset table, with the build profile it allows.
- Summed irradiance of the extract vs published integrated-starlight values within 20% (provisional).
- Propagated positions vs ERFA for 100 random stars <= 0.01 arcsec.
- Preview image (all-sky over Twin Peaks at a stated UTC instant) in `gallery/` under 1 MB.

## ADR 0012 outcome (pending)

celestial-0008 proposed ADR 0012 on 2026-12-11. Its licence audit confirms Gaia DR3, Hipparcos and Tycho-2 are CC BY-NC 3.0 IGO (`research`), Yale BSC5 is probably Yale copyright and SKY2000 has no statement, so the `open` profile still has no star source. Record the human decision on ADR 0012 here.
