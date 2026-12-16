---
id: celestial-0010
layer: celestial
title: Find an open-profile star source: verify USNO and other US-government catalogue licences
status: open
owner:
branch:
claimed_at:
depends: [celestial-0005, celestial-0008]
metric: star source available in the open profile (yes/no); then celestial.star_photometry_err in open
---

## Goal

The `open` build has no star catalogue: Gaia DR3, Hipparcos and Tycho-2 are CC BY-NC 3.0 IGO, Yale BSC5 is probably Yale copyright, and SKY2000 has no statement (layer README dataset table, ADR 0014 item 7). Check whether US Naval Observatory catalogues (UCAC4, UCAC5, USNO-B1.0, and URAT1 if relevant) or other US-government works are public domain, and if one is, build the open-profile star extract from it.

## Context

Starting evidence, not a claim (found 2026-12-11):
- UCAC4 ReadMe (https://ftp.imcce.fr/pub/catalogs/UCAC4/readme_u4.txt): no licence statement; "comes free of charge"; citation requested.
- data.gov's NASA-harvested records for UCAC4 (https://catalog.data.gov/dataset/the-fourth-u-s-naval-observatory-ccd-astrograph-catalog) and USNO-B1.0 (https://catalog.data.gov/dataset/united-states-naval-observatory-b1-0-catalog) list `https://www.usa.gov/government-works` as the licence. That is catalogue metadata, not USNO's own statement.
- USNO staff work is a US federal work (17 USC 105) only for what USNO employees produced. Traps:
  - UCAC4 merges third-party data: Hipparcos and Tycho-2 for bright stars (CC BY-NC), APASS B/V/g/r/i and 2MASS photometry. Each merged column needs its own licence or must be dropped.
  - UCAC5 is reduced onto Gaia DR1 positions; whether ESA's CC BY-NC licence reaches derived positions must be settled.
  - USNO-B1.0 is measured from Schmidt survey plates (POSS etc.); its photometry is photographic B/R/I, not V, and the plates' terms are unchecked.
- Bright stars (V < 6) saturate in UCAC; the naked-eye stars may need a separate open source.
- Agents do not contact data providers; if a written statement from USNO is needed, list it as an owner option.

## Acceptance criteria

- For each candidate: the licence or public-domain statement quoted with a URL and check date, plus a verdict per merged column, in the layer README dataset table.
- If a candidate passes: an open-profile extract (V < 8 points plus the faint map, or as far as the source allows) and `celestial.star_photometry_err` and astrometry measured in the open profile, with the gap to the research profile reported.
- If none passes: say so, and list the next candidates (for example building from public-domain survey data).
