# Light of 5 October 2026 at the Valley View: turned leaves in sun, shade, haze and camera

Lane `season-autumn`, 2026-12-25. **Ran**: `layers/camera-optics/examples/autumn_light.rs` (CPU: `celestial`,
`atmosphere`, the camera's CPU twin `display.rs`), pod 5. **Measured by others**: linked. **Estimate**: marked.
Air: AOD550 0.024, season-spring's October value (Onaqui, clean quarter). Albedo of the land 0.11 / 0.09 / 0.06.

## Light

| MDT | sun el, az | beam lx | sky lx (level) | diffuse/global | beam over sky, R G B | EV100, stand-in frame |
|---|---|---|---|---|---|---|
| 08:30 | 10.6, 106 | 67,000 | 4,730 | 0.28 | 27 / 13 / 4.6 | 13.3 |
| 13:15 | 44.3, 180 | 110,900 | 7,490 | 0.088 | 25 / 14 / 6.7 | 14.7 |
| 18:00 | 10.8, 254 | 67,700 | 4,770 | 0.27 | 27 / 13 / 4.7 | 13.3 |
| 21 June 13:30 | 72.7, 181 | 113,100 | 7,900 | 0.068 | 23 / 14 / 6.8 | 15.0 |

The EV of a real frame depends on what is in it; this one is half sky at 10 degrees, half land.

**Measured at 13:15** (NOAA [SOLRAD](https://gml.noaa.gov/aftp/data/radiation/isis/README_SOLRAD.txt) slc, valley floor,
30 September to 10 October 2017 to 2026, 44 clear days of 110, broadband W/m2): beam on level ground over diffuse is
9.5 on the clean quarter (DNI 970, DHI 71), 8.5 at the median (937, 78), 5.4 on the hazy quarter. libRadtran at AOD
0.050 (runs of hour-1300) gives about 8.4 broadband at this height, and a lux ratio 0.87 times the broadband one. In
lux: measured 8.2 clean, 7.3 median; engine 7.8 at AOD 0.050 (hour-sum's table) and 10.3 at 0.024. **October air over
the city is hazier than over Onaqui: about 0.05 at the median, 0.030 to 0.035 on the clean quarter (estimate).**
season-spring keeps 0.024, because the rest is city haze, which ADR 0021 leaves out. For a photo of today's October use
`--aod 0.05`. At 08:30 and 18:00 the station's screen passed no day, so low sun is not checked against a measurement.

**Ribs of the front** (flanks of 35 degrees facing south-west and north-west, no cast shadows, reasoned geometry):

| MDT | SW flank lx | NW flank lx | ratio | shadow of a 100 m rib |
|---|---|---|---|---|
| 08:30 | 4,300 | 4,300 | 1.0 | 530 m: the whole west front is in its own shade |
| 13:15 | 102,000 | 38,000 | 2.7 | 100 m: the best modelling of the day |
| 18:00 | 48,000 | 33,000 | 1.5 | 520 m, but away from the viewer in the valley |
| June 13:30 | 109,000 | 82,000 | 1.3 | 31 m |

So noon in October shows the ribs with twice June's contrast. In the morning only sky colour can shape the front.

## Leaves through the camera

`signal` is the share of sensor saturation (0.681 shows as white in the photo profile). Aspen yellow is a measured leaf
([measured-optics](../measured-optics.md)); the others and every turned transmittance are the autumn lane's estimates.
Display bytes; the hue is the shift in CIELAB degrees from the scene's own colour.

| leaf | light | signal | photo profile (DoRF) | hue | app default | `--look cinematic` before | after |
|---|---|---|---|---|---|---|---|
| aspen yellow | 08:30, faces sun | 1.05 .59 .02 | 255 248 24 | +16 | 255 224 49 | **255 252 247** | 237 201 93 |
| | 08:30, backlit | .77 .38 .01 | 255 221 12 | +13 | 240 195 34 | 255 234 203 | 230 180 56 |
| | 13:15, faces sun | .58 .37 .01 | 247 219 20 | +6 | 223 193 44 | 255 225 155 | 215 177 45 |
| | 13:15, open shade | .02 .02 .00 | 28 28 6 | 0 | 53 53 14 | 26 22 0 | same |
| maple red | 08:30, faces sun | .62 .08 .04 | 250 99 50 | +5 | 227 106 72 | 255 113 69 | 243 102 55 |
| | 08:30, backlit | .45 .05 .02 | 232 70 27 | +2 | 207 86 52 | 229 73 13 | same |
| maple orange | 08:30, faces sun | .83 .42 .04 | 255 228 53 | +16 | 245 201 75 | 255 239 218 | 231 185 84 |
| oak russet | 13:15, faces sun | .29 .11 .04 | 201 120 58 | +3 | 176 119 78 | 186 106 46 | same |

1. **Photo profile and app default: no channel leaves the gamut.** Neither curve produces a value under 0. Red alone
   clips, only on aspen and orange maple facing a low sun or lit from behind, and turns them up to 20 degrees towards
   yellow. Photographs do the same: from dark to bright leaves the median hue goes from 69 to 90 degrees on aspen
   (Alpine Loop, October 2005) and from 51 to 82 on bigtooth maple (Zion, October 2012), with red at 254 or more on 7
   and 9% of the coloured pixels and blue at 2 or less on 20 and 8%. Nothing to fix.
2. **The display looks bleached sunlit leaves. Fixed.** The highlight shoulder of `cinematic`, `wide`, `balanced` and
   `field` was made to bring grey clouds back to white and pushed every bright surface there. A yellow leaf facing the
   08:30 sun kept 3% of its chroma. The shoulder is now scaled by how neutral the scene colour is (smallest over largest
   channel, 0.15 to 0.45): the leaf keeps 72%, greys and golden clouds (R/B 1.39, ratio 0.72) are unchanged. Strongly
   red sunset cloud (ratio under 0.45) gets less of the shoulder: not yet judged in a picture.
3. **`--response phone` clips blue to 0 on every turned leaf in sun** (its saturation of 1.48 acts after the curve).
   It is opt-in; hue moves by up to 19 degrees. Left to the camera lane.
4. **Lit from behind, a leaf is brighter than the same leaf with the sun at 60 degrees** (aspen .77 against .54), so the
   glow is there. It may be too weak: turned leaves have R + T near 0.95 where they hardly absorb, which puts aspen's red
   transmittance near 0.44, not 0.37 (estimate, no measurement found).

## Haze

Canopies from above at full colour, looking across the sun, 08:30 / 13:15, photo profile bytes:

| canopy | 0 km | 3 km | 10 km | 20 km |
|---|---|---|---|---|
| maple | 45 16 10 / 80 27 14 | 59 39 50 / 85 41 44 | 83 84 116 / 95 69 95 | 106 123 160 / 105 95 134 |
| aspen | 46 33 13 / 78 59 22 | 58 56 54 / 83 70 52 | 81 95 118 / 93 90 100 | 105 130 161 / 103 111 136 |
| oak | 67 35 18 / 109 61 30 | 77 57 58 / 112 72 58 | 97 96 120 / 118 92 104 | 117 130 162 / 124 112 138 |

At 13:15 maple is still red against its surroundings at 10 km, but as plum, not as orange. The Forest Service photo from
Grandeur Peak (11 October 2019, 12:08) shows that plum on maple slopes a few kilometres away. At 08:30 the path in front of
a dark slope is brighter than the slope from about 10 km, and only a hint of colour is left. Within 10 degrees of the sun
nothing is left at 10 km. These follow from the air model and are not faults. The shade of a mountain on the air itself is
not in this table (ADR 0132, goldenhour).

## Not done

Low-sun irradiance against a measurement; transmittance of a turned leaf; hour-by-hour meter of a real frame.
