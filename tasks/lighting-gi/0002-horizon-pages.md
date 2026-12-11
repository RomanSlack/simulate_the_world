---
id: lighting-gi-0002
layer: lighting-gi
title: "Horizon pages: 16-sector terrain horizons per resident page, with an f64 reference"
status: claimed
owner: claude-agent-horizon
branch: lighting-gi/0002-horizon-pages
claimed_at: 2026-12-11
depends: [lighting-gi-0006, terrain-0005]
metric: lighting.horizon_err_deg
---

## Goal

Build the far segment of sun visibility and sky occlusion (spec Decision 1 and 2). For every resident terrain page, compute horizon elevation angles in 16 azimuth sectors (u16) on the GPU from the area-weighted height pyramid. Only terrain farther than r_h counts, and Earth curvature and refraction (coefficient 0.13) are included. Levels combine by maximum, so far occluders come from coarse pages.

## Context

Spec sections Decision 1, Decision 4 rule 4, Outputs (`light.horizon_pages`), Budgets (`lighting.horizon` 0.10 ms amortized, 64 MB cache). Method: Timonen and Westerholm 2010 (linear-time sweep per direction). Needs `terrain.height_pages` exposed as a shared resource (request in the spec's Inputs). Until then, read the pages through a stand-in loader from the data pipeline pyramid.

## Acceptance criteria

- `horizon_ref` on the CPU in f64: brute force along each azimuth to 150 km, curvature and refraction included. Unit-tested on an analytic cone and a sphere cap.
- GPU horizon pages over the Salt Lake area pages: `lighting.horizon_err_deg` p99 <= 0.25 deg over 10^4 random points x 16 sectors at every data level.
- Sun-disc visibility from the pages (fraction of the limb-darkened disc above the interpolated horizon) vs `horizon_ref` at sun elevations 2, 5, 10, 20 deg: abs error <= 0.05.
- Generation cost per page and per frame on the `dive-orbit-to-valley` page arrival pattern, through `tools/gpu-lock` with clocks recorded. Within 0.10 ms per frame p99, or the measured gap reported.
- A gallery image: Wasatch morning shadows from horizon pages alone at sun elevation 10 deg over the valley.
- No em-dashes.
