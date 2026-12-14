# ADR 0044: Millcreek distance and cloud detail

**Status:** Proposed
**Date:** 2026-12-14
**Affects:** trees-broadleaf, grass, clouds

## Context

The [1080p spring walk](../../gallery/2026-12-14/shimmer/index.md) shows bright
green crowns against a smooth valley floor. High clouds have broad areas of
nearly uniform extinction. The 2:1 presentation filter cannot recover detail
absent from the source.

## Decision

Evaluate three independent changes at the same poses, exposure and weather.
When a broadleaf card represents unresolved branches, include some of the
species' bark in the reflected light and reduce transmission accordingly.
Use existing footprint-filtered patch fields to vary the shading of grass
and sagebrush beyond explicit blades. Use the existing filtered erosion field
inside the high cloud sheet on CPU and GPU. Preserve placement, terrain,
the ERA5 column inputs and the interfaces between layers.

## Alternatives considered

| Option | Cost |
|---|---|
| Global desaturation | Changes the grass, snow and sky too |
| Extra trees | Changes the ecology without new evidence |
| More ray steps alone | Cannot vary extinction inside a uniform sheet |

## Consequences

The unresolved twig share and patch contrast are hypotheses. Test them against
control frames. Keep a default change pending human review and valid timing.

## How we would know we were wrong

Reject a change that bleaches the crowns, makes a visible band at the grass
handoff, shifts the mean cloud brightness substantially, or trades spatial
detail for temporal noise. Inspect the moving and stationary views separately.

## Measurement on 2026-12-14

Use the [walk path](../../layers/grass/tools/shimmer-walk.path.toml) and
[replay flags](../../layers/grass/tools/shimmer.sh) for the filtered walk
with v4n terrain. For scoring set `--frames 0:90 --exif 8,0.002,100` and
`STW_RECORD_CRF=0`. Render at 3840x2160 into a 1920x1080 target and use
`STW_GRASS_PPR_SCALE=0.5`. The gallery uses the temporary May grass trial
from valley-view-0032. Set PSSP6, POSE, ACHY and HECO26 cured shares to
0.35, 0.25, 0.30 and 0.30 respectively, with cured RGB [0.254, 0.226,
0.192]. These are preview values. The checked-in species tables stay intact.

Run `python3 apps/stw/tools/millcreek.py control.mp4 trial.mp4` on the
lossless captures. The [gallery](../../gallery/2026-12-14/distance/index.md)
contains viewing copies. The scores use ten frames starting at 0.64 s,
with identical camera logs and the same May 10, 2012 21 UTC ERA5 field.

| Fixed region, 8-bit display values | Control | Combined |
|---|---:|---:|
| Tree crop, 95th percentile of green minus red | 27.5 | 21.2 |
| Far ground, mean row coefficient of variation after 8 px horizontal blur | 0.0384 | 0.0616 |
| Far ground, mean luma | 56.20 | 55.78 |
| Far ground, mean absolute change between frames | 0.642 | 0.714 |
| Upper sky, mean absolute difference between 4 and 32 px horizontal blurs | 0.625 | 0.943 |
| Upper sky, mean luma | 120.86 | 120.73 |
| Upper sky, mean absolute change between frames | 0.660 | 0.663 |
| Near grass, mean luma | 93.39 | 93.40 |

These are scene-specific diagnostics. The crop contains background and
some bark. Temporal differences include real motion and more texture can
raise them. They do not establish physical accuracy or a reduction in
shimmer. The high sheet now uses the full billow displacement and twice
the signed erosion variation, clamped at zero extinction. Reusing the
billow samples keeps the texture fetch count unchanged. Check other
weather days for bias before promoting the change.
