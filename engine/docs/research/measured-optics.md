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
| `leaf_cottonwood_plains` | plains cottonwood (*Populus deltoides*) | **0.080 / 0.103 / 0.056** | 0.074 / 0.098 / 0.054 to 0.107 / 0.140 / 0.060 | **0.071 / 0.099 / 0.009** | 37, -9, +12 | 20/20 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_cottonwood_balsam` | balsam poplar (closest relative of narrowleaf cottonwood) | **0.064 / 0.081 / 0.044** | 0.060 / 0.075 / 0.042 to 0.067 / 0.088 / 0.047 | **0.051 / 0.064 / 0.001** | 33, -8, +11 | 13/13 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_aspen` | quaking aspen | **0.050 / 0.074 / 0.033** | 0.044 / 0.063 / 0.030 to 0.057 / 0.085 / 0.038 | **0.053 / 0.075 / 0.004** | 31, -11, +14 | 120/120 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_aspen_splib` | quaking aspen, Colorado, upper side | **0.050 / 0.071 / 0.034** | 0.044 / 0.065 / 0.032 to 0.071 / 0.098 / 0.047 | - | 30, -10, +13 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_aspen_under` | quaking aspen, underside | **0.230 / 0.260 / 0.149** | one sample | - | 57, -9, +16 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_white_oak` | white oaks (*Q. garryana, alba, macrocarpa*: same section as Gambel oak) | **0.068 / 0.097 / 0.044** | 0.051 / 0.073 / 0.036 to 0.083 / 0.115 / 0.050 | **0.059 / 0.084 / 0.002** | 35, -11, +15 | 38/38 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_maple` | sugar maple (bigtooth maple is its western sister species) | **0.069 / 0.098 / 0.035** | 0.053 / 0.073 / 0.031 to 0.094 / 0.129 / 0.040 | **0.088 / 0.116 / 0.000** | 35, -12, +19 | 81/81 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_box_elder` | box elder | **0.080 / 0.110 / 0.040** | 0.070 / 0.096 / 0.036 to 0.088 / 0.124 / 0.041 | **0.103 / 0.134 / 0.015** | 38, -12, +20 | 9/9 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_willow` | willow (*Salix interior, alba*) | **0.095 / 0.118 / 0.050** | 0.084 / 0.107 / 0.044 to 0.104 / 0.129 / 0.071 | **0.062 / 0.087 / 0.000** | 39, -10, +18 | 15/15 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_red_osier` | red osier dogwood | **0.091 / 0.126 / 0.039** | 0.075 / 0.106 / 0.037 to 0.108 / 0.149 / 0.044 | **0.079 / 0.107 / 0.000** | 40, -14, +23 | 18/18 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_snowberry` | snowberry | **0.053 / 0.085 / 0.028** | 0.045 / 0.076 / 0.024 to 0.063 / 0.101 / 0.031 | **0.076 / 0.103 / 0.001** | 33, -14, +19 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_rose` | Nootka rose | **0.063 / 0.097 / 0.031** | 0.056 / 0.084 / 0.028 to 0.069 / 0.106 / 0.033 | **0.097 / 0.127 / 0.004** | 35, -14, +20 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_chokecherry` | cherry (*Prunus serotina, pensylvanica*, for chokecherry) | **0.066 / 0.093 / 0.039** | 0.056 / 0.081 / 0.036 to 0.075 / 0.105 / 0.043 | **0.075 / 0.106 / 0.004** | 35, -11, +16 | 24/24 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_oregon_grape` | Oregon grape | **0.089 / 0.125 / 0.042** | 0.082 / 0.116 / 0.041 to 0.104 / 0.143 / 0.044 | **0.110 / 0.142 / 0.004** | 40, -13, +21 | 10/10 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_fir` | balsam fir (for subalpine and white fir) | **0.065 / 0.088 / 0.033** | 0.053 / 0.074 / 0.028 to 0.086 / 0.115 / 0.036 | **0.017 / 0.025 / 0.000** | 34, -11, +18 | 19/19 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_spruce` | spruce (*Picea glauca, mariana, rubens, abies*) | **0.069 / 0.091 / 0.036** | 0.055 / 0.072 / 0.025 to 0.093 / 0.121 / 0.057 | **0.022 / 0.031 / 0.001** | 34, -10, +17 | 34/34 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_white_fir` | white fir sprays, Sierra Nevada | **0.110 / 0.137 / 0.070** | 0.093 / 0.116 / 0.057 to 0.140 / 0.168 / 0.094 | - | 42, -10, +15 | 18 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `needle_ponderosa` | ponderosa pine needles | **0.109 / 0.128 / 0.067** | 0.092 / 0.103 / 0.057 to 0.146 / 0.186 / 0.077 | - | 41, -8, +14 | 18 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `needle_engelmann` | Engelmann spruce needles, Colorado | **0.082 / 0.104 / 0.050** | one sample | - | 37, -9, +15 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_blue_spruce` | blue spruce needles, Colorado | **0.078 / 0.103 / 0.083** | one sample | - | 37, -7, +4 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_pine` | pine (*Pinus strobus, resinosa, rigida*) | **0.082 / 0.107 / 0.042** | 0.070 / 0.092 / 0.034 to 0.091 / 0.116 / 0.049 | **0.032 / 0.042 / 0.010** | 37, -11, +18 | 35/35 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `needle_lodgepole_old` | lodgepole pine, needles over 1 year, June to October | **0.112 / 0.148 / 0.050** | 0.101 / 0.135 / 0.045 to 0.127 / 0.165 / 0.055 | - | 43, -13, +23 | 38 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `needle_lodgepole_new` | lodgepole pine, this year's needles | **0.120 / 0.163 / 0.049** | 0.113 / 0.155 / 0.044 to 0.142 / 0.185 / 0.060 | - | 45, -15, +26 | 29 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `needle_pinyon` | pinyon pine needles | **0.076 / 0.090 / 0.038** | one sample | - | 35, -8, +17 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `needle_juniper` | juniper sprays | **0.136 / 0.134 / 0.069** | one sample | - | 43, -5, +16 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_sagebrush` | big sagebrush leaves, Montana, June to September | **0.288 / 0.307 / 0.228** | 0.213 / 0.233 / 0.177 to 0.383 / 0.380 / 0.277 | - | 61, -5, +10 | 34 | [Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series) |
| `leaf_sagebrush_splib` | sagebrush leaves | **0.277 / 0.266 / 0.158** | 0.259 / 0.242 / 0.147 to 0.292 / 0.290 / 0.168 | - | 58, -4, +16 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_rabbitbrush` | rabbitbrush | **0.155 / 0.165 / 0.095** | one sample | - | 47, -6, +14 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `leaf_saltbush` | saltbush | **0.281 / 0.267 / 0.122** | one sample | - | 58, -6, +23 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `grass_fescue` | Idaho fescue (closest measured bunchgrass) | **0.085 / 0.107 / 0.046** | 0.072 / 0.092 / 0.037 to 0.097 / 0.120 / 0.053 | **0.044 / 0.058 / 0.004** | 37, -10, +17 | 6/6 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_bluegrass` | Kentucky bluegrass | **0.095 / 0.130 / 0.053** | 0.089 / 0.124 / 0.045 to 0.104 / 0.140 / 0.060 | **0.096 / 0.126 / 0.000** | 41, -12, +18 | 6/6 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_brome` | smooth brome | **0.113 / 0.148 / 0.054** | 0.092 / 0.121 / 0.048 to 0.135 / 0.176 / 0.058 | **0.101 / 0.125 / 0.005** | 43, -13, +22 | 60/60 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `grass_wet_meadow` | reed canarygrass and bluejoint (wet meadow) | **0.111 / 0.147 / 0.056** | 0.093 / 0.125 / 0.045 to 0.128 / 0.167 / 0.066 | **0.083 / 0.106 / 0.004** | 43, -13, +21 | 87/87 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `leaf_cattail` | cattail | **0.086 / 0.117 / 0.061** | 0.076 / 0.103 / 0.045 to 0.096 / 0.136 / 0.068 | **0.014 / 0.022 / 0.000** | 39, -11, +13 | 73/73 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |
| `sedge_cottongrass` | cottongrass sedge (*Eriophorum*) | **0.088 / 0.104 / 0.036** | 0.081 / 0.096 / 0.032 to 0.110 / 0.121 / 0.040 | **0.025 / 0.031 / 0.004** | 37, -10, +21 | 23/23 | [CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2) |

### Autumn, cured and dead plant matter

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `autumn_aspen_yellowgreen` | aspen, turning | **0.326 / 0.280 / 0.031** | one sample | - | 59, -8, +50 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `autumn_aspen_yellow` | aspen, full yellow | **0.510 / 0.327 / 0.013** | one sample | - | 65, +1, +63 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dry_oak_leaf` | oak leaf, dried | **0.161 / 0.178 / 0.084** | one sample | - | 48, -8, +19 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_grass_clean` | clean cured grass: wild oat and mixed grass litter, golden grass, medusahead | **0.295 / 0.201 / 0.100** | 0.234 / 0.155 / 0.072 to 0.385 / 0.274 / 0.144 | - | 53, +4, +22 | 7 | [ECOSTRESS](https://speclib.jpl.nasa.gov/), [USGS splib07](https://doi.org/10.3133/ds1035) |
| `litter_grass_old` | grass litter, mostly decomposed (grey-brown thatch, duff) | **0.153 / 0.115 / 0.078** | 0.150 / 0.113 / 0.077 to 0.157 / 0.118 / 0.078 | - | 41, +3, +12 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `litter_oak` | oak leaf litter | **0.370 / 0.273 / 0.167** | 0.291 / 0.207 / 0.114 to 0.372 / 0.275 / 0.169 | - | 60, +3, +18 | 3 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `litter_broadleaf` | mixed broadleaf litter | **0.227 / 0.157 / 0.096** | 0.205 / 0.139 / 0.087 to 0.249 / 0.176 / 0.105 | - | 48, +4, +16 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `litter_fir` | white fir needles, dry | **0.199 / 0.131 / 0.079** | 0.196 / 0.129 / 0.077 to 0.213 / 0.141 / 0.086 | - | 45, +5, +16 | 3 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `litter_pine` | pine needles, dry (ponderosa, sugar, Coulter) | **0.240 / 0.140 / 0.077** | 0.170 / 0.109 / 0.063 to 0.279 / 0.163 / 0.089 | - | 47, +8, +19 | 9 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `twigs_dead` | shrub branches and twigs | **0.157 / 0.127 / 0.098** | 0.121 / 0.102 / 0.080 to 0.185 / 0.143 / 0.111 | - | 43, +2, +8 | 7 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `wood_fresh` | fresh sawn cedar and pine, a new break | **0.363 / 0.204 / 0.110** | 0.247 / 0.123 / 0.057 to 0.423 / 0.299 / 0.193 | - | 55, +10, +23 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `wood_weathered_grey` | cedar weathered grey, medium to high: snags, logs, fence rails | **0.142 / 0.105 / 0.074** | 0.131 / 0.091 / 0.059 to 0.150 / 0.121 / 0.091 | - | 40, +3, +10 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `wood_weathered_moss` | cedar, heavily weathered, with moss | **0.105 / 0.088 / 0.063** | one sample | - | 36, +1, +9 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `bark_fir` | white fir bark | **0.129 / 0.102 / 0.074** | 0.104 / 0.084 / 0.061 to 0.155 / 0.120 / 0.086 | - | 39, +2, +9 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `bark_ponderosa` | ponderosa pine bark | **0.224 / 0.194 / 0.167** | 0.194 / 0.170 / 0.147 to 0.255 / 0.218 / 0.186 | - | 52, +2, +6 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `bark_pine` | other pine bark (Coulter, sugar, eastern white) | **0.116 / 0.090 / 0.069** | 0.086 / 0.071 / 0.055 to 0.133 / 0.097 / 0.075 | - | 37, +3, +8 | 6 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `bark_oak` | oak bark with lichen and moss | **0.098 / 0.085 / 0.058** | 0.081 / 0.068 / 0.043 to 0.114 / 0.102 / 0.075 | - | 35, -0, +9 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `bark_maple` | maple bark with lichen and moss | **0.179 / 0.156 / 0.111** | 0.136 / 0.119 / 0.083 to 0.222 / 0.192 / 0.142 | - | 47, -0, +10 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `bark_birch` | paper birch bark (the only pale bark measured: upper bound for aspen) | **0.543 / 0.500 / 0.432** | 0.541 / 0.497 / 0.424 to 0.546 / 0.502 / 0.439 | - | 76, +0, +7 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `cured_grass_golden` | golden dry grass, Colorado | **0.221 / 0.159 / 0.081** | one sample | - | 48, +3, +20 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_annual_grass` | cured annual grasses in the field (goatgrass, medusahead) | **0.170 / 0.114 / 0.057** | 0.139 / 0.096 / 0.048 to 0.225 / 0.144 / 0.070 | - | 42, +4, +19 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `cured_cheatgrass` | cheatgrass, cured, reddish | **0.132 / 0.090 / 0.057** | 0.127 / 0.084 / 0.051 to 0.135 / 0.096 / 0.064 | - | 37, +4, +13 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dry_tumbleweed` | tumbleweed, dry | **0.223 / 0.143 / 0.072** | one sample | - | 46, +5, +20 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `dead_pine_needles` | lodgepole pine needles, red-brown | **0.202 / 0.110 / 0.049** | one sample | - | 42, +8, +23 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Whole canopies seen from above (shadows and gaps included: a check on the render, not a leaf colour)

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `canopy_sagebrush_utah` | big sagebrush crowns, Rush Valley Utah, 1 to 2 m above, June to September | **0.094 / 0.078 / 0.049** | 0.075 / 0.064 / 0.040 to 0.123 / 0.101 / 0.064 | - | 34, +0, +11 | 190 | [Rush Valley UT](https://doi.org/10.21232/C2C083) |
| `canopy_sagebrush_steppe` | sagebrush steppe, Yellowstone (airborne) | **0.110 / 0.088 / 0.061** | 0.079 / 0.062 / 0.036 to 0.129 / 0.104 / 0.079 | - | 36, +1, +10 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_bunchgrass` | fescue and wheatgrass steppe, Yellowstone, August (airborne) | **0.097 / 0.076 / 0.043** | 0.068 / 0.055 / 0.023 to 0.116 / 0.091 / 0.057 | - | 34, +1, +13 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_spruce_fir` | Engelmann spruce and subalpine fir forest (airborne) | **0.026 / 0.025 / 0.015** | 0.021 / 0.020 / 0.011 to 0.028 / 0.029 / 0.019 | - | 18, -2, +7 | 5 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_douglas_fir` | Douglas fir forest (airborne) | **0.031 / 0.030 / 0.018** | 0.023 / 0.022 / 0.011 to 0.036 / 0.038 / 0.029 | - | 20, -2, +8 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_lodgepole` | lodgepole pine forest (airborne) | **0.029 / 0.026 / 0.014** | 0.025 / 0.022 / 0.008 to 0.049 / 0.047 / 0.037 | - | 18, -1, +9 | 11 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_aspen` | aspen forest (airborne) | **0.039 / 0.042 / 0.022** | one sample | - | 24, -4, +10 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_oak_scrub` | blue oak bushes, whole | **0.046 / 0.041 / 0.017** | 0.043 / 0.039 / 0.017 to 0.051 / 0.044 / 0.019 | - | 24, -2, +14 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `canopy_sedge_willow` | sedge and willow wetland (airborne) | **0.070 / 0.069 / 0.039** | 0.063 / 0.064 / 0.038 to 0.078 / 0.074 / 0.043 | - | 31, -3, +11 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Rock, coatings and lichen

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `rock_quartzite_grey` | quartzite, grey to buff (chips and coarse crush) | **0.377 / 0.330 / 0.281** | 0.301 / 0.272 / 0.242 to 0.459 / 0.388 / 0.311 | - | 65, +2, +7 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_quartzite_pink` | quartzite, pink to purple | **0.356 / 0.280 / 0.244** | 0.199 / 0.159 / 0.147 to 0.469 / 0.365 / 0.317 | - | 61, +5, +7 | 3 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_quartzite_red` | quartzite, iron red | **0.306 / 0.133 / 0.085** | 0.304 / 0.127 / 0.071 to 0.307 / 0.140 / 0.100 | - | 48, +17, +19 | 2 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_granite` | grey granite, granodiorite, monzonite, solid faces (Little Cottonwood stock type) | **0.236 / 0.225 / 0.202** | 0.162 / 0.164 / 0.146 to 0.303 / 0.286 / 0.258 | - | 55, -0, +4 | 10 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_argillite_grey` | grey slate and dark shale (for argillite), solid faces | **0.103 / 0.105 / 0.103** | 0.080 / 0.080 / 0.077 to 0.167 / 0.168 / 0.157 | - | 39, -1, +0 | 7 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_argillite_red` | red slate | **0.252 / 0.163 / 0.148** | one sample | - | 50, +9, +7 | 1 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_shale_brown` | brown and buff shale, chips | **0.255 / 0.209 / 0.169** | 0.174 / 0.134 / 0.105 to 0.366 / 0.307 / 0.254 | - | 54, +2, +8 | 7 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `rock_limestone_grey` | grey limestone, solid faces | **0.268 / 0.246 / 0.217** | 0.111 / 0.102 / 0.089 to 0.398 / 0.386 / 0.372 | - | 57, +1, +5 | 10 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `desert_varnish` | desert varnish | **0.072 / 0.061 / 0.051** | 0.062 / 0.056 / 0.045 to 0.084 / 0.060 / 0.052 | - | 30, +2, +4 | 3 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_yellowgreen` | *Xanthoparmelia* (yellow-green foliose) | **0.228 / 0.221 / 0.118** | 0.224 / 0.219 / 0.116 to 0.233 / 0.222 / 0.120 | - | 53, -5, +18 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_orange` | *Xanthoria* (orange) | **0.265 / 0.076 / 0.000** | one sample | - | 40, +21, +56 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_bright_yellow` | *Acarospora* (bright yellow crust) | **0.346 / 0.339 / 0.081** | one sample | - | 63, -10, +40 | 1 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `lichen_dark` | *Lecidea* (grey to dark crust) | **0.128 / 0.107 / 0.072** | 0.087 / 0.072 / 0.049 to 0.168 / 0.143 / 0.092 | - | 39, +0, +11 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Soil, crust, mud and salt

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `soil_valley_dry` | valley floor soils, dry (17 series: Saltair, Taylorsville, Bingham, ...) | **0.236 / 0.186 / 0.134** | 0.138 / 0.109 / 0.063 to 0.358 / 0.285 / 0.218 | - | 51, +2, +11 | 17 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `soil_valley_wet` | valley floor soils, moist | **0.085 / 0.060 / 0.037** | 0.042 / 0.028 / 0.019 to 0.156 / 0.112 / 0.070 | - | 30, +3, +11 | 17 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `soil_foothill_dry` | foothill and fan soils, dry (11 series: Harkers, Wallsburg, ...) | **0.156 / 0.110 / 0.070** | 0.089 / 0.059 / 0.036 to 0.267 / 0.184 / 0.128 | - | 41, +4, +13 | 11 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `soil_foothill_wet` | foothill and fan soils, moist | **0.089 / 0.060 / 0.034** | 0.045 / 0.028 / 0.015 to 0.089 / 0.059 / 0.036 | - | 30, +4, +13 | 11 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `soil_mountain_dry` | mountain soils, dry (9 series: Agassiz, Lucky Star, ...) | **0.089 / 0.059 / 0.036** | 0.089 / 0.059 / 0.034 to 0.300 / 0.200 / 0.123 | - | 30, +4, +12 | 9 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `soil_mountain_wet` | mountain soils, moist | **0.045 / 0.028 / 0.015** | 0.045 / 0.028 / 0.015 to 0.099 / 0.057 / 0.025 | - | 20, +4, +11 | 9 | [NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/) |
| `playa_mud_dry` | playa mud, dry (Stonewall Playa NV) | **0.484 / 0.343 / 0.213** | 0.475 / 0.337 / 0.207 to 0.493 / 0.350 / 0.220 | - | 67, +5, +20 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `salt_clean` | clean salt powders (halite, thenardite): the bright limit of a salt crust, real ones hold mud | **0.864 / 0.839 / 0.789** | 0.810 / 0.764 / 0.677 to 0.895 / 0.861 / 0.815 | - | 93, -0, +3 | 10 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `burnt_ground` | burnt ground surface | **0.035 / 0.030 / 0.026** | 0.032 / 0.028 / 0.025 to 0.039 / 0.032 / 0.026 | - | 20, +1, +3 | 2 | [USGS splib07](https://doi.org/10.3133/ds1035) |

### Snow and ice

| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |
|---|---|---|---|---|---|---|---|
| `snow_fine` | pure snow, fine grains (modelled by the library below 2.08 um wavelength) | **0.983 / 0.991 / 0.992** | one sample | - | 100, -0, -0 | 1 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `snow_medium` | pure snow, medium grains | **0.969 / 0.982 / 0.985** | one sample | - | 99, -0, -0 | 1 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `snow_coarse` | pure snow, coarse grains | **0.953 / 0.974 / 0.978** | one sample | - | 99, -1, -0 | 1 | [ECOSTRESS](https://speclib.jpl.nasa.gov/) |
| `snow_melting` | melting snow, clean to slush | **0.692 / 0.696 / 0.692** | 0.637 / 0.640 / 0.635 to 0.795 / 0.800 / 0.799 | - | 87, -0, +0 | 4 | [USGS splib07](https://doi.org/10.3133/ds1035) |
| `snow_slush` | slush over ground | **0.506 / 0.514 / 0.488** | 0.225 / 0.231 / 0.214 to 0.583 / 0.586 / 0.557 | - | 77, -1, +2 | 5 | [USGS splib07](https://doi.org/10.3133/ds1035) |

<!-- table:end -->

## Satellite bands to colour: one matrix

The albedo pages, the June crown medians and the rock end members hold satellite band reflectances (red 620 to 670, green 545 to 565, blue 459 to 479 nm; HLS is gain-fitted to those MODIS bands). They need this once, at the point where they are read: `bands_to_rgb` in [`src/bands.rs`](../../layers/materials/src/bands.rs) and [`shaders/include/bands.slang`](../../layers/materials/shaders/include/bands.slang), with the inverse.

| | from red band | green band | blue band |
|---|---|---|---|
| R | 0.8376 | 0.3125 | -0.1501 |
| G | 0.0600 | 0.7085 | 0.2315 |
| B | -0.1376 | -0.0546 | 1.1922 |

Each row sums to 1, so grey stays grey. Fitted by `tools/band_matrix.py`, every material class weighted equally. Median error over the class, R / G / B:

| class | spectra | bands read as colour | after the matrix |
|---|---|---|---|
| green leaf | 568 | 18 / 19 / 9% | 3.1 / 2.4 / 3.3% |
| dry plant, bark | 58 | 3 / 5 / 10% | 1.7 / 0.1 / 0.6% |
| plant canopy, field | 56 | 8 / 9 / 10% | 1.7 / 0.4 / 1.6% |
| rock, soil | 53 | 1 / 2 / 4% | 0.1 / 0.3 / 0.1% |
| snow | 12 | 1 / 0 / 0% | 0.3 / 0.2 / 0.5% |
| rangeland plots | 90 | 2 / 5 / 9% | 0.5 / 0.4 / 0.9% |
| NEON open ground | 585 | 5 / 8 / 5% | 2.5 / 0.6 / 3.5% |
| NEON tree canopy | 399 | 19 / 19 / 3% | 2.6 / 2.7 / 3.7% |

This answers step 3 of ADR 0034: reading bands as colour fails its 3% rule for plants and passes only for snow. An earlier matrix fitted to NEON canopies alone (rows summing to 1.04, 0.98, 1.09) turned grey 0.30 into 0.312 / 0.295 / 0.327 and tinted snow violet; do not use it.

## Local forest and brush from above, by greenness

NEON airborne spectra of Red Butte Canyon above Salt Lake City (1 m pixels, 62,500 of them), through the same conversion. The greener the pixel, the less ground, twig and litter shows in it, so the last rows are the crowns themselves.

| pixels | n | R / G / B | G/R 10, 50, 90% | same pixels in bands, G/R |
|---|---|---|---|---|
| NDVI 0.2 to 0.4, dry grass and soil | 274 | 0.157 / 0.121 / 0.078 | 0.73, 0.77, 0.88 | 0.87 |
| 0.4 to 0.6 | 656 | 0.104 / 0.084 / 0.053 | 0.75, 0.81, 0.90 | 0.95 |
| 0.6 to 0.7 | 934 | 0.076 / 0.066 / 0.040 | 0.82, 0.88, 0.95 | 1.09 |
| 0.7 to 0.8 | 3444 | 0.058 / 0.055 / 0.032 | 0.90, 0.96, 1.03 | 1.31 |
| 0.8 to 0.85 | 3371 | 0.048 / 0.050 / 0.026 | 0.99, 1.04, 1.11 | 1.54 |
| 0.85 to 0.9 | 2534 | 0.040 / 0.044 / 0.022 | 1.07, 1.13, 1.21 | 1.79 |
| 0.9 to 0.95 | 720 | 0.015 / 0.019 / 0.015 | 1.19, 1.29, 1.51 | 2.21 |

So a crown seen from above has G/R about 1.1 to 1.3. A 30 m conifer cell reads 1.04 because it holds ground: giving that hue to the crowns turns them brown (tried on 2026-12-24 at vv014).

## Audit of the engine's constants (2026-12-24)

Factor is the engine's value over the measured one. Lab error is the shift of a and b (negative a: too green; negative b: too blue). Values are those at the start of the night of 2026-12-24 unless the note says otherwise; the state column was checked against every lane's branch at 22:35 the same night. A leaf standing in for another species is marked by its table id, so treat 10 to 20% there as noise.

| layer (lane) | constant | engine | measured (id) | factor R / G / B | G/R | Lab error a, b | state |
|---|---|---|---|---|---|---|---|
| trees-conifer (`conifer-b`) | needle reflectance `stand/src/lib.rs` `NEEDLE_R` | 0.0631/0.165/0.0437 | 0.069/0.091/0.036 (`needle_spruce`) | 0.91 / 1.82 / 1.23 | 2.62 vs 1.31 | -16, +8 | fixed on `swarm/conifer-b`, in band space with the inverse matrix; `NEEDLE_CALIB` and `NEEDLE_LIT` need a new fit |
| trees-conifer (`conifer-b`) | needle transmittance `NEEDLE_T` | 0.0109/0.0605/0.0007 | 0.022/0.031/0.001 (`needle_spruce:T`) | 0.50 / 1.93 / - | 5.55 vs 1.45 | -16, +7 | fixed on `swarm/conifer-b` |
| trees-conifer (`conifer-b`) | aspen leaf `LEAF_R` | 0.0523/0.139/0.0419 | 0.050/0.074/0.033 (`leaf_aspen`) | 1.05 / 1.88 / 1.26 | 2.66 vs 1.48 | -13, +8 | fixed on `swarm/conifer-b`, aspen now has its own constant |
| trees-conifer (`conifer-b`) | aspen leaf `LEAF_T` | 0.0284/0.12/0.0034 | 0.053/0.075/0.004 (`leaf_aspen:T`) | 0.53 / 1.59 / - | 4.21 vs 1.41 | -17, +5 | fixed on `swarm/conifer-b` |
| trees-conifer (`conifer-near`) | fir bark `near.rs` | 0.15/0.11/0.08 | 0.129/0.102/0.074 (`bark_fir`) | 1.17 / 1.08 / 1.09 | 0.73 vs 0.79 | +2, +1 | fine |
| trees-conifer (`conifer-near`) | spruce and pine bark `near.rs` | 0.21/0.2/0.19 | 0.117/0.090/0.069 (`bark_pine`) | 1.80 / 2.22 / 2.76 | 0.95 vs 0.77 | -2, -6 | too grey and about twice too bright; no spruce bark spectrum |
| trees-broadleaf (`valley-trees`) | cottonwood leaf at the start of the night | 0.075/0.15/0.04 | 0.087/0.121/0.053 (`leaf_cottonwood_fremont`) | 0.86 / 1.24 / 0.75 | 2.00 vs 1.39 | -9, +9 | fixed on `swarm/valley-trees` |
| trees-broadleaf (`valley-trees`) | cottonwood transmittance | 0.05/0.12/0.02 | 0.071/0.099/0.009 (`leaf_cottonwood_plains:T`) | 0.70 / 1.22 / 2.20 | 2.40 vs 1.38 | -9, -5 | fixed on `swarm/valley-trees` |
| trees-broadleaf (`valley-trees`) | oak transmittance | 0.03/0.08/0.015 | 0.059/0.084/0.002 (`leaf_white_oak:T`) | 0.51 / 0.95 / - | 2.67 vs 1.42 | -6, -14 | fixed on `swarm/valley-trees` |
| trees-broadleaf (`valley-trees`) | oak bark | 0.2/0.19/0.17 | 0.098/0.085/0.058 (`bark_oak`) | 2.03 / 2.24 / 2.95 | 0.95 vs 0.86 | +0, -6 | one lichened red oak sample: treat as a hint |
| trees-broadleaf (`aspen`) | `ASPEN_JUNE` far crown | 0.046/0.082/0.03 | 0.039/0.042/0.022 (`canopy_aspen`) | 1.18 / 1.97 / 1.37 | 1.78 vs 1.06 | -11, +6 | fixed on `swarm/aspen` |
| grass (`grass`) | straw at the start of the night `STRAW` | 0.36/0.28/0.1 | 0.295/0.201/0.100 (`cured_grass_clean`) | 1.22 / 1.39 / 1.00 | 0.78 vs 0.68 | -5, +9 | fixed on `swarm/grass` (0.33 / 0.235 / 0.112) |
| grass (`grass`) | basin wildrye, saltgrass, sacaton: cured and heads | 0.327/0.26/0.093 | 0.295/0.201/0.100 (`cured_grass_clean`) | 1.11 / 1.29 / 0.93 | 0.80 vs 0.68 | -6, +8 | fixed on `swarm/grass` |
| grass (`grass`) | Geyer's sedge green | 0.059/0.109/0.04 | 0.088/0.104/0.036 (`sedge_cottongrass`) | 0.67 / 1.05 / 1.11 | 1.85 vs 1.18 | -7, -3 | fixed on `swarm/grass` |
| grass (`grass`) | green blade at the start of the night `GREEN` | 0.06/0.105/0.05 | 0.095/0.130/0.053 (`grass_bluegrass`) | 0.63 / 0.81 / 0.94 | 1.75 vs 1.37 | -2, -5 | fixed on `swarm/grass` |
| shrubs (`shrubs`) | `THICKET_RGB` oak and maple brush from above | 0.025/0.05/0.024 | 0.045/0.041/0.017 (`canopy_oak_scrub`) | 0.55 / 1.23 / 1.39 | 2.00 vs 0.89 | -10, -4 | a local NEON band value, right as such; `swarm/shrubs` now converts it (0.033 / 0.043 / 0.023, better than the blue oak stand-in here) |
| shrubs (`shrubs`) | `MAHOGANY_RGB` | 0.029/0.054/0.026 | 0.045/0.041/0.017 (`canopy_oak_scrub`) | 0.64 / 1.33 / 1.50 | 1.86 vs 0.89 | -10, -3 | same: band value, now converted on `swarm/shrubs` |
| shrubs (`shrubs`) | `SAGE_RGB` sagebrush from above | 0.12/0.12/0.087 | 0.094/0.078/0.049 (`canopy_sagebrush_utah`) | 1.28 / 1.54 / 1.76 | 1.00 vs 0.83 | -3, -3 | drawn hue is now `SAGE_HUE`, between leaf and crown |
| grass (`grass`) | `SHRUB_REFL` shrubs in the far grass | 0.1/0.11/0.075 | 0.094/0.078/0.049 (`canopy_sagebrush_utah`) | 1.06 / 1.41 / 1.52 | 1.10 vs 0.83 | -5, -2 | fixed on `swarm/grass` |
| flowers (`flowers`) | `GREEN` leaf | 0.066/0.132/0.036 | 0.085/0.107/0.046 (`grass_fescue`) | 0.78 / 1.24 / 0.78 | 2.00 vs 1.25 | -11, +7 | too green; stem fine |
| geology (`terrain-b`) | quartzite end member (`index.json`) | 0.237/0.209/0.153 | 0.241/0.198/0.138 (`see note`) | 0.99 / 1.06 / 1.10 | 0.88 vs 0.82 | -1, -2 | converted on load on `swarm/optics-rock`, lands after slopes |
| geology (`terrain-b`) | limestone end member | 0.15/0.137/0.0854 | 0.156/0.126/0.074 (`see note`) | 0.97 / 1.09 / 1.16 | 0.91 vs 0.81 | -2, -2 | same |
| geology (`terrain-b`) | conifer canopy end member (rest class 1) | 0.0431/0.0649/0.026 | 0.052/0.055/0.021 (`see note`) | 0.82 / 1.19 / 1.21 | 1.51 vs 1.04 | -6, -1 | same |
| materials (`optics`) | lichen over quartzite `QZ_LICHEN`, times the end member | 0.123/0.12/0.101 | 0.228/0.221/0.118 (`lichen_yellowgreen`) | 0.54 / 0.54 / 0.86 | 0.98 vs 0.97 | +4, -14 | old rock material only (`STW_QZ_WEATHERED=0` or 1): hue 1.6x too blue |
| geology (`terrain-b`) | foliose lichen `rockface.slang` | 0.27/0.272/0.215 | 0.228/0.221/0.118 (`lichen_yellowgreen`) | 1.18 / 1.23 / 1.82 | 1.01 vs 0.97 | +2, -10 | blue: use the measured value |
| terrain-micro (`boulders`) | lichen on stones | 0.3/0.33/0.1 | 0.228/0.221/0.118 (`lichen_yellowgreen`) | 1.31 / 1.50 / 0.85 | 1.10 vs 0.97 | -8, +16 | too bright and too green |
| snow-ice (`water-snow`) | `ALBEDO_FRESH` | 0.94/0.955/0.96 | 0.953/0.974/0.978 (`snow_coarse`) | 0.99 / 0.98 / 0.98 | 1.02 vs 1.02 | +0, +0 | fine |
| grass (`grass`) | valley ground under steppe | 0.22/0.18/0.125 | 0.236/0.186/0.134 (`soil_valley_dry`) | 0.93 / 0.97 / 0.93 | 0.82 vs 0.79 | -1, +1 | fine |

For the three rock end members "measured" is the same satellite value through the matrix above.

The pattern: almost every hand-set plant colour had G/R between 1.75 and 2.7 where leaves measure 1.2 to 1.6. That is what a leaf model or a satellite gives in narrow bands, copied into a colour channel.

## Where the blue foliage at the photo poses comes from

The question was vv001: "darkest foliage b* -13.6 against +0.4 in the photo".

1. **The +0.4 is not foliage on the mountain.** The darkest 1% of the scored region of the vv001 photo is overhead wires, poles and the tops of near trees (b* +2.7 and +14.7 in the two largest tree patches), which the wire and tree masks miss. At 13 to 16 km the photo's own darkest quarter is b* -17.7 to -18.6 as shot, and the engine's is -16.1 to -16.3. At this pose the engine is not too blue. Do not climb on that number; mask those pixels first.
2. **At vv014 (2 to 3.5 km) the excess is real, and it is an added offset, not the leaves.** The table takes the darkest 2% of pixels in each distance band as the light added in front of the slope, and swaps the engine's for the photo's:

| distance | darkest quarter b*: photo | engine | engine with the photo's offset |
|---|---|---|---|
| 2.0 to 2.5 km | +8.1 | -3.0 | +6.3 |
| 2.5 to 2.9 km | -0.1 | -9.6 | +2.4 |
| 2.9 to 3.5 km | +3.0 | -7.3 | +2.4 |

The engine's offset is 0.024 to 0.030 in luminance (photo 1.0) and strongly blue; the photo's is 0.006 to 0.015. camera-optics-0009 had already found the photo at or below the aerosol-free floor there, with the engine's in-scatter agreeing with libRadtran, so no leaf colour can close it. It belongs to the haze in front of a shaded slope and to the camera response (`light`, `camera`). Painting leaves yellower to hide it would make them wrong at every other distance.
3. **What the leaves did contribute** is green, not blue: 18 to 19% from reading bands as colour, and the constants in the audit.

4. **Checked with the ground painted black.** `STW_STAND_DEBUG=12` leaves only the light added by the air. Against the darkest quarter of the normal frame at the same pose:

| pose, distance | air alone, share of blue | share of green | blue over green of what is left (the surface) |
|---|---|---|---|
| vv014, 2.0 to 2.5 km | 68% | 27% | 0.43 |
| vv014, 2.5 to 2.9 km | 94% | 49% | 0.17 |
| vv001, 13.3 to 14.6 km | 98% | 79% | 0.12 |
| vv001, 14.6 to 16.3 km | 97% | 80% | 0.21 |

The surfaces themselves are yellow-green in the engine at both poses; the blue is air. These shares decode the frames as plain sRGB, so they carry the camera curve's error, and "air alone" is the median of the blackest 6% of pixels in each band.

## Where the mountain colours stand

Lab of the darkest quarter, middle half and bright quarter of the scored mountain region, photo as shot. "Trial" is a local merge of slopes, conifer-a, conifer-b, shrubs and this work on 2026-12-24, not a released state; most of its gain in brightness and shape is the other lanes' work.

| pose | image | dark | middle | bright |
|---|---|---|---|---|
| vv001 | photo | 47, -4, -16 | 52, -3, -13 | 60, 0, -4 |
| | start of the night | 47, -2, -16 | 52, -1, -12 | 57, 0, -8 |
| | trial | 47, -2, -15 | 53, -1, -11 | 60, +1, -6 |
| vv014 | photo | 20, -6, +4 | 39, -8, +12 | 68, 0, +10 |
| | start of the night | 27, -4, -7 | 44, -6, +3 | 63, -2, +6 |
| | trial | 23, -4, -8 | 42, -6, +3 | 71, -1, +8 |
| vv009 | photo | 52, -2, -27 | 57, -3, -27 | 64, -5, -22 |
| | start of the night | 40, -3, -10 | 47, -2, -8 | 54, -1, -6 |
| | trial | 44, -3, -10 | 52, -1, -7 | 60, 0, -5 |

Lit rock and mid slopes are now within a few units at vv001 and vv014. What is left is the shaded foliage at vv014 (12 units too blue, light added in front of it, see above) and all of vv009, where the photo is far hazier and bluer than the render at every brightness (its camera cast is large too: green over red 1.36 on grey concrete).

## Gaps

No measured spectrum found for Gambel oak (white oaks stand in), bigtooth maple (sugar and red maple), bluebunch wheatgrass (fescue, bluegrass), curl-leaf mahogany, aspen bark (birch is an upper bound), spruce bark, biological soil crust and salt crust; no transmittance for Fremont cottonwood, sagebrush and rabbitbrush. The Johns Hopkins soil spectra in ECOSTRESS were left out: many read about 0 from 400 to 430 nm, an offset error that makes soils too orange. Local soils use the Munsell colours in the official series descriptions instead. The open leaf sets that need a login (ANGERS, LOPEX) were not used.

## Method and checks

`layers/materials/tools/spectra_to_rgb.py` integrates each spectrum with the engine's own observer, matrix and TSIS-1 sun (read from `layers/celestial/src`), channel c = integral(r_c q E) / integral(r_c E), the definition `stw_ocean::bio::band_effective` uses. Checks: a flat spectrum keeps its value; all 24 ColorChecker chips agree within 0.0016 with the independent `colour-science` library. Changing the light from sunlight to blue skylight (wavelength^-3) or a low sun (wavelength^2) moves a needle's channels by at most 0.004, so one set of numbers serves all lights.

Held by tests: `layers/materials/tests/colour_constants.rs` reads the layers' constants from the code (list with the measured material of each: `tests/data/colour_constants.txt`) and compares them with the ranges above. A new constant gets a row there, a deliberate departure the note `known:` with its reason. All of them with file, line and verdict: `cargo test -p stw-materials --test colour_constants list -- --ignored --nocapture`.

Rebuild: `python layers/materials/tools/measured_optics.py --data DIR` (sources and folder layout in the script header; the entries are in `measured_optics_entries.py`).
