# ADR 0048. Optical scatter from a visible Moon

**Status** Proposed
**Date** 2026-12-12
**Affects** apps/stw, camera-optics, atmosphere

## Context

The renderer already computes the Moon's phase, relative distance,
irradiance and atmospheric aureole. The eye has a CIE disability
glare model but apps/stw supplies no observer light sources. Applying
a fixed veil from the ephemeris alone would shine through mountains.

## Decision

Send the night key's refracted direction and radius to camera-optics.
Use the existing histogram dispatch to sum RGB radiance times pixel
solid angle across the visible disc. Count pixels above 1 cd/m², a
separation between luminous lunar terrain and diffuse night sky. Keep
three fixed-point GPU counters out of histogram readback. Partial
occlusion, extinction and phase affect the sum automatically. This
also accounts for disc samples lost off the sensor. The eye currently
uses the same crop.

Use the existing CIE 146:2002 observer function with separation softened
in quadrature by the angular radius. Its hemisphere integral at the
default age and pigmentation is 0.141 at 0.54° diameter. Transfer 14%
from the resolved core. For camera use a normalized Moffat wing of
index 1.5, with 0.5% energy as a provisional lens hypothesis. Neither
profile changes light reaching the ground. The camera fraction needs
a measured lens, RAW captures and exposure metadata before calibration.
See [CIE range](https://files.cie.co.at/x046_2019/x046-PO159.pdf)
and [Talvala et al. on camera glare](https://graphics.stanford.edu/papers/glare_removal/).

## Verification and limitations

Use a dark image and a two-by-two pixel 0.14 lx source to verify that
only visible flux raises the surrounds, decreases with angle and stays
out of metering. Check matched tripod, eye and lunar exposure at the
same FOV and time for each pair. Hard HDR clipping at very low adaptation
can underestimate flux. The CIE veil models contrast loss, with perceived
appearance still dependent on the display and adaptation. A 22° ice
crystal halo would require microphysics. No ring is added.

A second halo survived behind terrain with optics disabled. In the
atmosphere composite estimate the blocked fraction of the foreground
column from four reversed-depth probes toward the projected key light.
Suppress only the excess over the 10° Mie pedestal. This approximation
affects Sun and Moon, fades at screen edges and misses offscreen blockers.
