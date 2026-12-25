# Do the forms of water agree? (agree-water, 2026-12-25)

Hard rule 4: finer detail must agree with coarser detail. This is the table for lakes, rivers and
the sea, on top of `swarm/water-snow` 558bfc67. **Version 1.** Nothing here has been rendered:
numbers come from CPU twins and from the data files, and each says which.

## Forms

| form | code | draws | hands over to |
|---|---|---|---|
| lake, explicit waves | `lakes.slang` fs_lakes, 3 wave cascades | nearest lake within `WAVES_RANGE_M` | each cascade fades by footprint; its variance moves into the glint and mirror |
| lake, statistical | same, `res = 0` | everywhere else in the region raster | land mirrored in the water fades out over 6 to 9 km |
| lake, coverage | same, `t_fine` | footprint over 20 to 80 m | per-pixel shore to the coverage pyramid |
| river, near | `rivers.slang` fs_rivers | footprint under a few cm | octaves of 60, 18, 5.4 and 2.2 cm fade between 1/2 and 1/4 of their length |
| river, far | same, all octaves gone | up to the edge of the river grid | no next form: thin rivers thin out by coverage |
| sea | `terrain.slang` fs_color, `h_ortho < 0` | everywhere below sea level | one form at all distances |
| other lakes and rivers | albedo pages (measured colour) | outside the region raster | drawn as land: no mirror, no glint |

## River: near against far

Twin: `layers/water-rivers/tools/agree_forms.py` (`--old` for the state before). It copies the
noise hash, `bedform.slang`, the foam, the slope budget, Fresnel, glint, water column and bed line
by line, without stones, falls or inlets. Checked against the shader by reading only: its noise
spread (0.215) equals the shader's own constant (0.216). Sky: CIE clear gradation. Ground albedo
under the water: 0.20, 0.17, 0.12 (assumed). Means over 60,000 points of one reach.

Before the fixes, ratio of brightness to the 1.5 mm footprint:

| reach, view, sun | 1 cm | 3 cm | 10 cm | 40 cm | 3 m | slope variance near, far |
|---|---|---|---|---|---|---|
| cascade, from above, 45 | 0.99 | 1.10 | 1.13 | 1.05 | 0.99 | 0.052, 0.012 |
| cascade, 25 deg, sun behind | 1.04 | 1.25 | 1.22 | 1.21 | 1.21 | |
| cascade, 25 deg, toward a 20 deg sun | 1.08 | 1.15 | 1.45 | 2.04 | 2.06 | |
| step-pool, from above, 45 | 0.99 | 1.16 | 1.26 | 1.22 | 1.17 | 0.029, 0.014 |
| Big Cottonwood, 25 deg, toward a 20 deg sun | 1.11 | 1.23 | 1.77 | 3.06 | 3.65 | 0.067, 0.011 |
| pool-riffle, from above, 45 | 1.00 | 1.00 | 0.99 | 0.98 | 0.98 | 0.019, 0.017 |

Foam share agrees: 0.106 near and 0.118 far (cascade), 0.094 and 0.097 (Big Cottonwood).

**R1. Slope variance was lost with distance.** The waves were booked at 0.25 of amplitude squared,
but the noise gradient has 0.78 (measured, both axes); the lift by agitation and the foam's lumps
were not booked, and a half faded wave gave back `keep` instead of `keep^2`. A distant rapid was
4 to 6 times too smooth and its sun glint 2 to 3.6 times too bright.
**R2. The bed jumped by a fifth** where the drawn stones faded out (footprint 14 to 42 mm).

## Lake

**L1. Far shore and near shore stood at different levels.** The raster exists for January, June
and October and was chosen by calendar, while the per-pixel shore follows the month's level. In
August the raster was 0.31 m too high. The two rasters differ by 128 km^2 of water (region.json:
6,080 km^2 in June, 5,952 in January).
**L2. Water lost its skylight with height.** The ground adds the sky scattered between the eye and
the ground (`below_eye_sky`); both water passes read only the sky at the eye, which is black from
orbit. Not yet quantified on screen.
**L3. Land mirrored in a lake ends at 6 to 9 km.** Open, see the note to water-snow.
**L4. Averaging of the three wave cascades is sound**, checked by algebra: the variance removed
equals the variance of the faded slopes for nested bands.

## Meeting lines

River water is drawn first, lakes over it. A mouth changes water type at the lake's edge line
(2 cm soft). Only the five nearest mouths have a plume that hides it.
