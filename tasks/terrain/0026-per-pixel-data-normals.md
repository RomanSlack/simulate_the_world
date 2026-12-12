---
id: terrain-0026
layer: terrain
title: Per-pixel normals from the finest resident data pages, footprint-prefiltered
status: claimed
owner: claude-agent-terrain5
branch: terrain/0026-per-pixel-data-normals
claimed_at: 2026-12-12
depends: []
metric: ledge-band (3 to 15 m) hillshade contrast kept at 1.2 km and 5 km against the L23 hillshade truth
---

## Goal

Mountains read as smooth humps at range: terrain shades with vertex normals at about 4 px
spacing, so relief between the drawn level and the finest data level is lost. rock1's
hillshade check (gallery 1105, ADR 0027) measured the 3 to 15 m band keeping 0.94 of its
contrast at L22, 0.77 at L21 (1.2 km), 0.53 at L20 and 0.35 at L19 (5 km). The Olympus
quartzite ledges and ribs are in the L23 pages (slopes over 60 deg 0.168 against 0.161 in
the raw 3DEP DTM), so this is a shading problem, not a data problem.

## Approach

Per pixel, the normal comes from the finest resident data pages under the pixel, prefiltered
to the pixel footprint (ADR 0010: no shimmer). The normal variance that the prefilter removes
goes into roughness (normal length, LEAN or Toksvig style), and the mean is kept (rule 4).
The result is written into `terrain.normal`. geology_relief's octaves start below the data
level, so the two compose.

## Acceptance

- The 3 to 15 m band contrast at 1.2 km and 5 km is measured against the hillshade truth,
  and is higher than today's (0.77 and 0.35).
- Cost within terrain's frame slice (live, L40S, then the 4070 by the lead).
- The pop gate passes, and nothing shimmers in motion (prefiltered).
- An owner-view and a vv014 A/B against main, in the gallery.
