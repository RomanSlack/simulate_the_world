# Measured optics: linear reflectance and transmittance of this landscape

Use these numbers instead of guessing. Every value is a **measured spectrum** taken through the engine's colour convention (ADR 0034: CIE 1931 2 degree observer, sunlight, linear Rec.709), so it can be pasted into a shader as it stands. Machine-readable copy with the spectrum names: [`layers/materials/data/measured_optics.json`](../../layers/materials/data/measured_optics.json).

## How to use it

- **One leaf** entries are single leaves: use reflectance and transmittance in a shader that computes shadow and gaps itself. **Whole canopy** entries already contain the shadows between leaves: they check a rendered crown or a far-field mean, never a leaf colour. A conifer stand is about 3 times darker than its needles.
- Values are the median over n measured spectra per channel; the spread is the 10th to 90th percentile, so it is the natural range to jitter within. Jitter brightness much more than hue: across the green trees, shrubs and grasses G/R stays between 1.2 and 1.6 and B/R between 0.4 and 0.7 (grey-leaved sagebrush, rabbitbrush and saltbush: G/R 0.95 to 1.07; juniper 0.98; blue spruce B/R 1.07).
- Leaves transmit about as much red and green as they reflect and **almost no blue** (0.00 to 0.01). Light through a leaf is yellow-green. Needles transmit a third of what they reflect.
- Values clamped at 0 are slightly outside the Rec.709 gamut (negative before clamping).
- Leaves are measured in contact or in a sphere, so the glossy reflection of the cuticle (about 0.02 to 0.04, colourless) is inside the reflectance. If your shader adds its own specular, take 0.02 off each channel first.

## The three rules most of the wrong colours break

1. **Satellite bands are not colour channels.** A satellite's red, green and blue bands, or a leaf model averaged over them, read as linear R, G, B make every green plant too green and too blue: aspen reads 0.063 / 0.123 / 0.058 in MODIS bands and is 0.077 / 0.105 / 0.050 in colour. Red is 18% low, green 17% high, blue 16% high. The camera's red channel sees 580 to 620 nm, where leaves are brighter than at the 670 nm chlorophyll minimum.
2. **Leaf green is not saturated.** Measured G/R is 1.2 to 1.6 for one leaf. Anything above 1.7 is emerald and no species here does it. A **whole forest** seen from above is close to neutral: G/R 0.88 to 1.06 for lodgepole, spruce-fir, Douglas fir, aspen and oak scrub, because bark, dead twigs and litter show between the leaves.
3. **Cured grass is tan, not mustard.** Measured G/R is 0.64 to 0.75, B/R 0.32 to 0.44 and red 0.13 to 0.22.

## Table

<!-- table:begin (tools/measured_optics.py) -->

### Green leaves and needles, one leaf (use for the shaded leaf, with its transmittance)

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `leaf_cottonwood_fremont` | Fremont cottonwood, Flagstaff garden | **0.087 / 0.121 / 0.053** | 0.066 / 0.096 / 0.039 to 0.116 / 0.157 / 0.067 | - | 39, -12, +17 | 1139 | [Corbin 2020](https://data.ecosis.org/dataset/genetic-and-environmental-effects-on-hyperspectral-leaf-reflectance-in-fremont-cottonwood) |
| `leaf_cottonwood_plains` | plains cottonwood (*Populus deltoides*) | **0.081 / 0.103 / 0.056** | 0.074 / 0.098 / 0.054 to 0.107 / 0.140 / 0.060 | **0.072 / 0.098 / 0.008** | 37, -9, +12 | 20/20 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_cottonwood_balsam` | balsam poplar (closest relative of narrowleaf cottonwood) | **0.064 / 0.082 / 0.043** | 0.060 / 0.075 / 0.042 to 0.067 / 0.088 / 0.047 | **0.052 / 0.065 / 0.001** | 33, -8, +12 | 13/13 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_aspen` | quaking aspen | **0.050 / 0.074 / 0.033** | 0.044 / 0.063 / 0.030 to 0.057 / 0.085 / 0.038 | **0.053 / 0.076 / 0.004** | 31, -11, +13 | 120/120 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_aspen_splib` | quaking aspen, Colorado, upper side | **0.050 / 0.071 / 0.033** | 0.044 / 0.065 / 0.032 to 0.071 / 0.098 / 0.047 | - | 30, -10, +13 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_aspen_under` | quaking aspen, underside | **0.230 / 0.260 / 0.149** | one sample | - | 57, -9, +16 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_white_oak` | white oaks (*Q. garryana, alba, macrocarpa*: same section as Gambel oak) | **0.068 / 0.097 / 0.040** | 0.051 / 0.073 / 0.036 to 0.083 / 0.115 / 0.050 | **0.059 / 0.084 / 0.002** | 35, -12, +16 | 38/38 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_maple` | sugar maple (bigtooth maple is its western sister species) | **0.068 / 0.098 / 0.035** | 0.053 / 0.073 / 0.031 to 0.094 / 0.129 / 0.040 | **0.088 / 0.117 / 0.000** | 35, -13, +19 | 81/81 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_box_elder` | box elder | **0.079 / 0.111 / 0.039** | 0.070 / 0.096 / 0.036 to 0.088 / 0.124 / 0.041 | **0.105 / 0.133 / 0.015** | 38, -13, +20 | 9/9 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_willow` | willow (*Salix interior, alba*) | **0.091 / 0.118 / 0.046** | 0.084 / 0.107 / 0.044 to 0.104 / 0.129 / 0.071 | **0.064 / 0.085 / 0.000** | 39, -11, +19 | 15/15 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_red_osier` | red osier dogwood | **0.090 / 0.126 / 0.040** | 0.075 / 0.106 / 0.037 to 0.108 / 0.149 / 0.044 | **0.080 / 0.107 / 0.000** | 40, -14, +23 | 18/18 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_snowberry` | snowberry | **0.054 / 0.085 / 0.028** | 0.045 / 0.076 / 0.024 to 0.063 / 0.101 / 0.031 | **0.078 / 0.103 / 0.001** | 33, -14, +19 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_rose` | Nootka rose | **0.063 / 0.098 / 0.029** | 0.056 / 0.084 / 0.028 to 0.069 / 0.106 / 0.033 | **0.097 / 0.127 / 0.004** | 35, -14, +21 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_chokecherry` | cherry (*Prunus serotina, pensylvanica*, for chokecherry) | **0.064 / 0.093 / 0.039** | 0.056 / 0.081 / 0.036 to 0.075 / 0.105 / 0.043 | **0.074 / 0.105 / 0.004** | 35, -12, +16 | 24/24 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_oregon_grape` | Oregon grape | **0.091 / 0.125 / 0.042** | 0.082 / 0.116 / 0.041 to 0.104 / 0.143 / 0.044 | **0.111 / 0.141 / 0.004** | 40, -13, +21 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_fir` | balsam fir (for subalpine and white fir) | **0.065 / 0.088 / 0.032** | 0.053 / 0.074 / 0.028 to 0.086 / 0.115 / 0.036 | **0.019 / 0.026 / 0.000** | 34, -11, +18 | 19/19 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_spruce` | spruce (*Picea glauca, mariana, rubens, abies*) | **0.070 / 0.090 / 0.033** | 0.055 / 0.072 / 0.025 to 0.093 / 0.121 / 0.057 | **0.022 / 0.032 / 0.001** | 34, -10, +18 | 34/34 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_engelmann` | Engelmann spruce needles, Colorado | **0.082 / 0.104 / 0.050** | one sample | - | 37, -9, +15 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_blue_spruce` | blue spruce needles, Colorado | **0.078 / 0.103 / 0.083** | one sample | - | 37, -7, +4 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_pine` | pine (*Pinus strobus, resinosa, rigida*) | **0.084 / 0.106 / 0.042** | 0.070 / 0.092 / 0.034 to 0.091 / 0.116 / 0.049 | **0.032 / 0.041 / 0.009** | 37, -10, +18 | 35/35 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_lodgepole_old` | lodgepole pine, needles over 1 year, June to October | **0.112 / 0.149 / 0.049** | 0.101 / 0.135 / 0.045 to 0.127 / 0.165 / 0.055 | - | 43, -13, +24 | 38 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `needle_lodgepole_new` | lodgepole pine, this year's needles | **0.120 / 0.163 / 0.048** | 0.113 / 0.155 / 0.044 to 0.142 / 0.185 / 0.060 | - | 45, -15, +26 | 29 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `needle_pinyon` | pinyon pine needles | **0.076 / 0.090 / 0.038** | one sample | - | 35, -8, +17 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_juniper` | juniper sprays | **0.136 / 0.134 / 0.069** | one sample | - | 43, -5, +16 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_sagebrush` | big sagebrush leaves, Montana, June to September | **0.287 / 0.307 / 0.233** | 0.213 / 0.233 / 0.177 to 0.383 / 0.380 / 0.277 | - | 61, -5, +9 | 34 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `leaf_sagebrush_splib` | sagebrush leaves | **0.276 / 0.266 / 0.158** | 0.259 / 0.242 / 0.147 to 0.292 / 0.290 / 0.168 | - | 58, -4, +17 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_rabbitbrush` | rabbitbrush | **0.155 / 0.165 / 0.095** | one sample | - | 47, -6, +14 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_saltbush` | saltbush | **0.281 / 0.267 / 0.122** | one sample | - | 58, -6, +23 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `grass_fescue` | Idaho fescue (closest measured bunchgrass) | **0.085 / 0.107 / 0.046** | 0.072 / 0.092 / 0.037 to 0.097 / 0.120 / 0.053 | **0.042 / 0.059 / 0.004** | 37, -10, +17 | 6/6 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_bluegrass` | Kentucky bluegrass | **0.095 / 0.130 / 0.055** | 0.089 / 0.124 / 0.045 to 0.104 / 0.140 / 0.060 | **0.096 / 0.126 / 0.000** | 41, -12, +18 | 6/6 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_brome` | smooth brome | **0.112 / 0.149 / 0.053** | 0.092 / 0.121 / 0.048 to 0.135 / 0.176 / 0.058 | **0.101 / 0.125 / 0.006** | 43, -13, +22 | 60/60 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_wet_meadow` | reed canarygrass and bluejoint (wet meadow) | **0.111 / 0.147 / 0.057** | 0.093 / 0.125 / 0.045 to 0.128 / 0.167 / 0.066 | **0.082 / 0.105 / 0.003** | 43, -12, +20 | 87/87 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_cattail` | cattail | **0.086 / 0.117 / 0.061** | 0.076 / 0.103 / 0.045 to 0.096 / 0.136 / 0.068 | **0.014 / 0.022 / 0.000** | 39, -11, +13 | 73/73 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `sedge_cottongrass` | cottongrass sedge (*Eriophorum*) | **0.088 / 0.104 / 0.037** | 0.081 / 0.096 / 0.032 to 0.110 / 0.121 / 0.040 | **0.026 / 0.031 / 0.004** | 37, -10, +20 | 23/23 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |

### Autumn, cured and dead plant matter

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `autumn_aspen_yellowgreen` | aspen, turning | **0.326 / 0.280 / 0.031** | one sample | - | 59, -8, +50 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `autumn_aspen_yellow` | aspen, full yellow | **0.510 / 0.327 / 0.013** | one sample | - | 65, +1, +63 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dry_oak_leaf` | oak leaf, dried | **0.161 / 0.178 / 0.084** | one sample | - | 48, -8, +19 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_grass_golden` | golden dry grass, Colorado | **0.221 / 0.159 / 0.081** | one sample | - | 48, +3, +20 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_annual_grass` | cured annual grasses in the field (goatgrass, medusahead) | **0.156 / 0.117 / 0.060** | 0.139 / 0.096 / 0.048 to 0.225 / 0.144 / 0.070 | - | 41, +1, +18 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_cheatgrass` | cheatgrass, cured, reddish | **0.131 / 0.090 / 0.057** | 0.127 / 0.084 / 0.051 to 0.135 / 0.096 / 0.064 | - | 37, +4, +12 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dry_tumbleweed` | tumbleweed, dry | **0.223 / 0.143 / 0.072** | one sample | - | 46, +5, +20 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dead_pine_needles` | lodgepole pine needles, red-brown | **0.202 / 0.110 / 0.049** | one sample | - | 42, +8, +23 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Whole canopies seen from above (shadows and gaps included: a check on the render, not a leaf colour)

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `canopy_sagebrush_utah` | big sagebrush crowns, Rush Valley Utah, 1 to 2 m above, June to September | **0.093 / 0.078 / 0.049** | 0.075 / 0.064 / 0.040 to 0.123 / 0.101 / 0.064 | - | 34, -0, +11 | 190 | [Rush Valley UT](https://doi.org/10.21232/C2C083) |
| `canopy_sagebrush_steppe` | sagebrush steppe, Yellowstone (airborne) | **0.110 / 0.088 / 0.062** | 0.079 / 0.062 / 0.036 to 0.129 / 0.104 / 0.079 | - | 36, +1, +9 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_bunchgrass` | fescue and wheatgrass steppe, Yellowstone, August (airborne) | **0.099 / 0.075 / 0.043** | 0.068 / 0.055 / 0.023 to 0.116 / 0.091 / 0.057 | - | 34, +1, +13 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_spruce_fir` | Engelmann spruce and subalpine fir forest (airborne) | **0.026 / 0.026 / 0.014** | 0.021 / 0.020 / 0.011 to 0.028 / 0.029 / 0.019 | - | 18, -2, +8 | 5 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_douglas_fir` | Douglas fir forest (airborne) | **0.031 / 0.030 / 0.018** | 0.023 / 0.022 / 0.011 to 0.036 / 0.038 / 0.029 | - | 20, -2, +8 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_lodgepole` | lodgepole pine forest (airborne) | **0.029 / 0.025 / 0.014** | 0.025 / 0.022 / 0.008 to 0.049 / 0.047 / 0.037 | - | 18, -1, +9 | 11 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_aspen` | aspen forest (airborne) | **0.039 / 0.042 / 0.022** | one sample | - | 24, -4, +10 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_oak_scrub` | blue oak bushes, whole | **0.043 / 0.041 / 0.018** | 0.043 / 0.039 / 0.017 to 0.051 / 0.044 / 0.019 | - | 24, -3, +13 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_sedge_willow` | sedge and willow wetland (airborne) | **0.077 / 0.067 / 0.039** | 0.063 / 0.064 / 0.038 to 0.078 / 0.074 / 0.043 | - | 31, -1, +11 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Rock, coatings and lichen

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `rock_limestone_splib` | limestone | **0.215 / 0.189 / 0.153** | one sample | - | 51, +1, +7 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `desert_varnish` | desert varnish | **0.072 / 0.058 / 0.051** | 0.062 / 0.056 / 0.045 to 0.084 / 0.060 / 0.052 | - | 30, +3, +4 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_yellowgreen` | *Xanthoparmelia* (yellow-green foliose) | **0.228 / 0.221 / 0.118** | 0.224 / 0.219 / 0.116 to 0.233 / 0.222 / 0.120 | - | 53, -5, +18 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_orange` | *Xanthoria* (orange) | **0.265 / 0.076 / 0.000** | one sample | - | 40, +21, +56 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_bright_yellow` | *Acarospora* (bright yellow crust) | **0.346 / 0.339 / 0.081** | one sample | - | 63, -10, +40 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_dark` | *Lecidea* (grey to dark crust) | **0.127 / 0.107 / 0.071** | 0.087 / 0.072 / 0.049 to 0.168 / 0.143 / 0.092 | - | 39, +0, +11 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Soil, crust, mud and salt

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `playa_mud_dry` | playa mud, dry (Stonewall Playa NV) | **0.484 / 0.343 / 0.213** | 0.475 / 0.337 / 0.207 to 0.493 / 0.350 / 0.220 | - | 67, +5, +20 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `burnt_ground` | burnt ground surface | **0.035 / 0.030 / 0.025** | 0.032 / 0.028 / 0.025 to 0.039 / 0.032 / 0.026 | - | 20, +1, +3 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Snow and ice

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `snow_melting` | melting snow, clean to slush | **0.692 / 0.696 / 0.692** | 0.637 / 0.640 / 0.635 to 0.795 / 0.800 / 0.799 | - | 87, -0, +0 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `snow_slush` | slush over ground | **0.506 / 0.514 / 0.489** | 0.225 / 0.231 / 0.214 to 0.583 / 0.586 / 0.557 | - | 77, -1, +2 | 5 | [USGS splib07](https://doi.org/10.3133/ds1035) |

<!-- table:end -->

## Method and checks

`layers/materials/tools/spectra_to_rgb.py` integrates each spectrum with the engine's own observer, matrix and TSIS-1 sun (read from `layers/celestial/src`), channel c = integral(r_c q E) / integral(r_c E), the definition `stw_ocean::bio::band_effective` uses. Checks: a flat spectrum keeps its value; all 24 ColorChecker chips agree within 0.0016 with the independent `colour-science` library. Changing the light from sunlight to blue skylight (wavelength^-3) or a low sun (wavelength^2) moves a needle's channels by at most 0.004, so one set of numbers serves all lights.

Rebuild: `python layers/materials/tools/measured_optics.py --data DIR` (sources and folder layout in the script header; the entries are in `measured_optics_entries.py`).
