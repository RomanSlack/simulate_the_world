# Do the forms of water agree? (agree-water, 2026-12-25)

Hard rule 4: finer detail must agree with coarser detail. This is the table for lakes, rivers and
the sea, on top of `swarm/water-snow` 62e5bf88. **Version 2.** Nothing here has been rendered:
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
by line, without stones, falls or inlets. Checked by reading and by the run below: its noise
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
That holds up to 3 m of footprint; below a pixel xc-snow-water found the 1.2 m brook fall to 0.074 and fixes it.

After the fixes:

| reach, view, sun | 3 cm | 40 cm | 3 m | slope variance near, far |
|---|---|---|---|---|
| cascade, from above, 45 | 0.98 | 0.97 | 0.99 | 0.052, 0.030 |
| cascade, 25 deg, sun behind | 0.98 | 0.94 | 0.94 | |
| cascade, 25 deg, toward a 20 deg sun | 1.06 | 1.16 | 1.17 | |
| cascade, 8 deg, sun behind | 0.96 | 0.86 | 0.86 | |
| step-pool, from above, 45 | 0.98 | 0.97 | 0.91 | 0.029, 0.018 |
| step-pool, 25 deg, toward a 20 deg sun | 1.00 | 0.97 | 1.01 | |
| Big Cottonwood, 25 deg, sun behind | 0.95 | 0.88 | 0.87 | 0.067, 0.042 |
| Big Cottonwood, 25 deg, toward a 20 deg sun | 1.09 | 1.23 | 1.22 | |

Checked by another lane on the real shader: `xc-snow-water` compiled the shipped `fs_rivers` to C++
and ran it with these fixes and its own three (note of 00:30; constant sky, sun 45, 60 deg down).
Red of a 1.2 m cascade at 3 m and at 6,400 m: 0.0189 and 0.0387 with water-snow alone, 0.0191 and
0.0236 with both. That run does not separate its fixes from these.

Colour ratios, footprint 1.5 mm and 3 m: cascade from above R/G 1.06 and 1.06, B/G 0.84 and 0.84;
at 25 deg B/G 0.89 and 0.86; Big Cottonwood at 25 deg 0.96 and 0.90.

**R1. Slope variance was lost with distance. Fixed.** The waves were booked at 0.25 of amplitude
squared, but the noise gradient has 0.78 (measured, both axes); the lift by agitation and the
foam's lumps were not booked, and a half faded wave gave back `keep` instead of `keep^2`. A distant
rapid was 2 to 6 times too smooth, its sun glint up to 3.65 times too bright. Test:
`slope_variance_survives_the_footprint`.
**R2. The bed jumped by up to 29 %** where the drawn stones faded out (footprint 14 to 42 mm).
**Fixed:** unseen stones now keep their mean light. No test.
**R3. Open: far water is 6 to 14 % dim away from the sun**, most at low views. The mirrored sky
falls with the waves (1.67 to 1.03 at 8 deg). Not the twin: xc-snow-water sees it in the shipped shader (blue 0.78 to
0.86 far over near at 8 deg). Near waves count every pixel alike, far ones count facets by the area the eye sees, as
lakes.slang does near too. With that weight on the near mirror (`agree_forms.py --weight`) 8 deg gives 0.98 (cascade),
0.99 (step-pool), and at 25 deg 0.96, 0.95 and 0.92. Not put in the shader: it darkens near water by up to 23 % at 8 deg
(Big Cottonwood) and nobody could look at it tonight.
**R4. Open: glint of the cascade and Big Cottonwood is still 17 to 22 % bright far away.** What
remains lost is the change of depth and speed inside a reach, which returns to the mean.

## Lake

**L1. Far shore and near shore stood at different levels. Fixed.** The raster exists for January,
June and October and was chosen by calendar, while the per-pixel shore follows the month's level.
In August the raster was 0.31 m too high. The June and January rasters differ by 128 km^2 of water
(region.json of v1: 6,080 and 5,952 km^2). Now the raster nearest in level is drawn, at most 0.14 m
off. Test: `far_shore_stands_at_the_level_of_the_month`.
**L2. Water lost its skylight with height. Fixed in code, not seen.** The ground adds the sky
scattered between the eye and the ground (`below_eye_sky`); both water passes read only the sky at
the eye, which is black from orbit. By hand from that function (Rayleigh depth 0.05, 0.08, 0.20 above
1,300 m, aerosol 0.05, sun 45): 8, 10 and 17 % of the light on the water (R, G, B), and all of the
mirrored sky. No test and no picture.
**L3. Open: land mirrored in a lake ends at 6 to 9 km**, replaced by sky.
**L4. The three wave cascades conserve variance**, by algebra only: what `res` removes is the
variance of the faded nested bands.
**L5. Open: noise of 0.7 to 2.3 m on lake beds shallower than 3.2 m is not faded by footprint**
(`silt`, `weed` in fs_lakes), so wide shallows can shimmer from the air. By reading.

## Meeting lines

River water is drawn first, lakes over it. A mouth changes water type at the lake's edge line
(2 cm soft). Only the five nearest mouths have a plume that hides it. By reading, not measured.

## Not covered

Glint and mirror colour of lakes against sun height, trees standing in water (water-snow and
conifer-a have it), the sea against the lake optics, sun at 65 degrees, and any picture. The report
of a black Great Salt Lake on the horizon toward a low sun (goldenhour, 23:05) is not explained.
