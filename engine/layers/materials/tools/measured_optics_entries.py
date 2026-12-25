"""Which measured spectra stand for which material (input of measured_optics.py)."""

SOURCES = {
    "splib": "[USGS splib07](https://doi.org/10.3133/ds1035)",
    "eco": "[ECOSTRESS](https://speclib.jpl.nasa.gov/)",
    "cabo": "[CABO 2018-19](https://data.ecosis.org/dataset/cabo-2018-2019-leaf-level-spectra-v2)",
    "cotton": "[Corbin 2020](https://data.ecosis.org/dataset/genetic-and-environmental-effects-on-hyperspectral-leaf-reflectance-in-fremont-cottonwood)",
    "rush": "[Rush Valley UT](https://doi.org/10.21232/C2C083)",
    "nrcs": "[NRCS series descriptions](https://casoilresource.lawr.ucdavis.edu/sde/)",
    "missoula": "[Missoula MT](https://data.ecosis.org/dataset/missoula-montana-lodgepole-pine---big-sagebrush-time-series)",
}


def cabo(*species):
    r = [("rows", f"cabo_r.csv|species={s}") for s in species]
    return dict(r=r, t=[(k, p.replace("cabo_r", "cabo_t")) for k, p in r])


def splib(*pats):
    return dict(r=[("splib", p) for p in pats])


def eco(*pats):
    return dict(r=[("eco", p + "*") for p in pats])


def E(id, group, label, src, r, t=None):
    return dict(id=id, group=group, label=label, src=src.split(), r=r, t=t)


L = "Green leaves and needles, one leaf (use for the shaded leaf, with its transmittance)"
A = "Autumn, cured and dead plant matter"
C = "Whole canopies seen from above (shadows and gaps included: a check on the render, not a leaf colour)"
R = "Rock, coatings and lichen"
S = "Soil, crust, mud and salt"
W = "Snow and ice"

ENTRIES = [
    E("leaf_cottonwood_fremont", L, "Fremont cottonwood, Flagstaff garden", "cotton", [("columns", "cottonwood_home.csv|HOME20*")]),
    E("leaf_cottonwood_plains", L, "plains cottonwood (*Populus deltoides*)", "cabo", **cabo("Populus deltoides*")),
    E("leaf_cottonwood_balsam", L, "balsam poplar (closest relative of narrowleaf cottonwood)", "cabo", **cabo("Populus balsamifera*")),
    E("leaf_aspen", L, "quaking aspen", "cabo", **cabo("Populus tremuloides*")),
    E("leaf_aspen_splib", L, "quaking aspen, Colorado, upper side", "splib", **splib("Aspen_Aspen-1*", "Aspen_Leaf-*")),
    E("leaf_aspen_under", L, "quaking aspen, underside", "splib", **splib("Aspen_Aspen-2*")),
    E("leaf_white_oak", L, "white oaks (*Q. garryana, alba, macrocarpa*: same section as Gambel oak)", "cabo", **cabo("Quercus garryana*", "Quercus alba*", "Quercus macrocarpa*")),
    E("leaf_maple", L, "sugar maple (bigtooth maple is its western sister species)", "cabo", **cabo("Acer saccharum*")),
    E("leaf_box_elder", L, "box elder", "cabo", **cabo("Acer negundo*")),
    E("leaf_willow", L, "willow (*Salix interior, alba*)", "cabo", **cabo("Salix *")),
    E("leaf_red_osier", L, "red osier dogwood", "cabo", **cabo("Cornus sericea*")),
    E("leaf_snowberry", L, "snowberry", "cabo", **cabo("Symphoricarpos albus*")),
    E("leaf_rose", L, "Nootka rose", "cabo", **cabo("Rosa nutkana*")),
    E("leaf_chokecherry", L, "cherry (*Prunus serotina, pensylvanica*, for chokecherry)", "cabo", **cabo("Prunus *")),
    E("leaf_oregon_grape", L, "Oregon grape", "cabo", **cabo("Berberis aquifolium*")),
    E("needle_fir", L, "balsam fir (for subalpine and white fir)", "cabo", **cabo("Abies balsamea*")),
    E("needle_spruce", L, "spruce (*Picea glauca, mariana, rubens, abies*)", "cabo", **cabo("Picea *")),
    E("needle_white_fir", L, "white fir sprays, Sierra Nevada", "eco", **eco("vegetation.tree.abies.concolor.")),
    E("needle_ponderosa", L, "ponderosa pine needles", "eco", **eco("vegetation.tree.pinus.ponderosa.")),
    E("needle_engelmann", L, "Engelmann spruce needles, Colorado", "splib", **splib("Engelmann-Spruce_ES-Needls*")),
    E("needle_blue_spruce", L, "blue spruce needles, Colorado", "splib", **splib("Blue_Spruce*")),
    E("needle_pine", L, "pine (*Pinus strobus, resinosa, rigida*)", "cabo", **cabo("Pinus *")),
    E("needle_lodgepole_old", L, "lodgepole pine, needles over 1 year, June to October", "missoula", [("columns", "lodgepole-pine-old-needle-spectra-site?.csv|on*")]),
    E("needle_lodgepole_new", L, "lodgepole pine, this year's needles", "missoula", [("columns", "lodgepole-pine-new-needle-spectra-site?.csv|n*")]),
    E("needle_pinyon", L, "pinyon pine needles", "splib", **splib("Pinon_Pine*")),
    E("needle_juniper", L, "juniper sprays", "splib", **splib("Juniper_IH91*")),
    E("leaf_sagebrush", L, "big sagebrush leaves, Montana, June to September", "missoula", [("columns", "big-sagebrush-leaf-spectra-site?.csv|sb*")]),
    E("leaf_sagebrush_splib", L, "sagebrush leaves", "splib", **splib("Sagebrush_IH91*", "Sagebrush_Sage-Leaves*")),
    E("leaf_rabbitbrush", L, "rabbitbrush", "splib", **splib("Rabbitbrush_ANP92*")),
    E("leaf_saltbush", L, "saltbush", "splib", **splib("Saltbrush_ANP92*")),
    E("grass_fescue", L, "Idaho fescue (closest measured bunchgrass)", "cabo", **cabo("Festuca idahoensis*")),
    E("grass_bluegrass", L, "Kentucky bluegrass", "cabo", **cabo("Poa pratensis*")),
    E("grass_brome", L, "smooth brome", "cabo", **cabo("Bromus inermis*")),
    E("grass_wet_meadow", L, "reed canarygrass and bluejoint (wet meadow)", "cabo", **cabo("Phalaris arundinacea*", "Calamagrostis canadensis*")),
    E("leaf_cattail", L, "cattail", "cabo", **cabo("Typha *")),
    E("sedge_cottongrass", L, "cottongrass sedge (*Eriophorum*)", "cabo", **cabo("Eriophorum *")),

    E("autumn_aspen_yellowgreen", A, "aspen, turning", "splib", **splib("Aspen_Aspen-3*")),
    E("autumn_aspen_yellow", A, "aspen, full yellow", "splib", **splib("Aspen_Aspen-4*")),
    E("dry_oak_leaf", A, "oak leaf, dried", "splib", **splib("Oak_Oak-Leaf-2*")),
    E("cured_grass_clean", A, "clean cured grass: wild oat and mixed grass litter, golden grass, medusahead", "eco splib",
      [("eco", "nonphotosyntheticvegetation.leaves.avena*"), ("eco", "nonphotosyntheticvegetation.leaves.none.none.vswir.vh357*"),
       ("eco", "nonphotosyntheticvegetation.leaves.none.none.vswir.vh359*"), ("eco", "nonphotosyntheticvegetation.leaves.unknown*"),
       ("splib", "Grass_Golden_Dry*"), ("splib", "Grass_CA01-TACA*")]),
    E("litter_grass_old", A, "grass litter, mostly decomposed (grey-brown thatch, duff)", "eco", **eco("nonphotosyntheticvegetation.leaves.none.none.vswir.vh356", "nonphotosyntheticvegetation.leaves.none.none.vswir.vh358")),
    E("litter_oak", A, "oak leaf litter", "eco", **eco("nonphotosyntheticvegetation.leaves.quercus")),
    E("litter_broadleaf", A, "mixed broadleaf litter", "eco", **eco("nonphotosyntheticvegetation.leaves.none.none.vswir.ll-")),
    E("litter_fir", A, "white fir needles, dry", "eco", **eco("nonphotosyntheticvegetation.needles.abies")),
    E("litter_pine", A, "pine needles, dry (ponderosa, sugar, Coulter)", "eco", **eco("nonphotosyntheticvegetation.needles.pinus")),
    E("twigs_dead", A, "shrub branches and twigs", "eco", **eco("nonphotosyntheticvegetation.branches.[acs]")),
    E("wood_fresh", A, "fresh sawn cedar and pine, a new break", "splib", **splib("Cedar_Shake_GDS357*", "Wood_Beam*")),
    E("wood_weathered_grey", A, "cedar weathered grey, medium to high: snags, logs, fence rails", "splib", **splib("Cedar_Shake_GDS359*", "Cedar_Shake_GDS361*")),
    E("wood_weathered_moss", A, "cedar, heavily weathered, with moss", "splib", **splib("Cedar_Shake_GDS360*")),
    E("bark_fir", A, "white fir bark", "eco", **eco("nonphotosyntheticvegetation.bark.abies")),
    E("bark_ponderosa", A, "ponderosa pine bark", "eco", **eco("nonphotosyntheticvegetation.bark.pinus.ponderosa")),
    E("bark_pine", A, "other pine bark (Coulter, sugar, eastern white)", "eco", **eco("nonphotosyntheticvegetation.bark.pinus.[cls]")),
    E("bark_oak", A, "oak bark with lichen and moss", "eco", **eco("nonphotosyntheticvegetation.bark.quercus")),
    E("bark_maple", A, "maple bark with lichen and moss", "eco", **eco("nonphotosyntheticvegetation.bark.acer")),
    E("bark_birch", A, "paper birch bark (the only pale bark measured: upper bound for aspen)", "eco", **eco("nonphotosyntheticvegetation.bark.betula")),
    E("cured_grass_golden", A, "golden dry grass, Colorado", "splib", **splib("Grass_Golden_Dry*")),
    E("cured_annual_grass", A, "cured annual grasses in the field (goatgrass, medusahead)", "splib", **splib("Grass_AETR*", "Grass_CA01-TACA*")),
    E("cured_cheatgrass", A, "cheatgrass, cured, reddish", "splib", **splib("Cheatgrass_*")),
    E("dry_tumbleweed", A, "tumbleweed, dry", "splib", **splib("Tumbleweed*")),
    E("dead_pine_needles", A, "lodgepole pine needles, red-brown", "splib", **splib("Lodgepole-Pine_LP-Needles-2*")),

    E("canopy_sagebrush_utah", C, "big sagebrush crowns, Rush Valley Utah, 1 to 2 m above, June to September", "rush", [("columns", "lib05????[abcdx].csv|*.txt:C*")]),
    E("canopy_sagebrush_steppe", C, "sagebrush steppe, Yellowstone (airborne)", "splib", **splib("Sagebrush_YNP*")),
    E("canopy_bunchgrass", C, "fescue and wheatgrass steppe, Yellowstone, August (airborne)", "splib", **splib("Grass-Fescue*YNP*")),
    E("canopy_spruce_fir", C, "Engelmann spruce and subalpine fir forest (airborne)", "splib", **splib("Espruce-Sfir_YNP*")),
    E("canopy_douglas_fir", C, "Douglas fir forest (airborne)", "splib", **splib("Douglas-Fir_YNP*")),
    E("canopy_lodgepole", C, "lodgepole pine forest (airborne)", "splib", **splib("Lodgepole-Pine_YNP*")),
    E("canopy_aspen", C, "aspen forest (airborne)", "splib", **splib("Aspen_YNP*")),
    E("canopy_oak_scrub", C, "blue oak bushes, whole", "splib", **splib("Oak_QUDU*")),
    E("canopy_sedge_willow", C, "sedge and willow wetland (airborne)", "splib", **splib("Sedge_YNP*", "Willow-Sedge*", "Willow_YNP*")),

    E("rock_quartzite_grey", R, "quartzite, grey to buff (chips and coarse crush)", "eco", **eco("rock.metamorphic.quartzite.solid.all.ap-958-111", "rock.metamorphic.quartzite.coarse.all.qrtzit5")),
    E("rock_quartzite_pink", R, "quartzite, pink to purple", "eco", **eco("rock.metamorphic.quartzite.solid.vswir.ward9", "rock.metamorphic.quartzite.coarse.all.qrtzit4")),
    E("rock_quartzite_red", R, "quartzite, iron red", "eco", **eco("rock.metamorphic.quartzite.coarse.all.qtzite[13]")),
    E("rock_granite", R, "grey granite, granodiorite, monzonite, solid faces (Little Cottonwood stock type)", "eco", **eco("rock.igneous.felsic.solid.all.granite_h[13]", "rock.igneous.felsic.solid.vswir.ward1[024]", "rock.igneous.intermediate.solid.all.granodior_h", "rock.igneous.intermediate.solid.all.monzonite", "rock.igneous.intermediate.solid.vswir.ward2[46]")),
    E("rock_argillite_grey", R, "grey slate and dark shale (for argillite), solid faces", "eco", **eco("rock.metamorphic.slate.solid.vswir.ward92", "rock.metamorphic.slate.coarse", "rock.sedimentary.shale.solid.vswir.ward5[134]")),
    E("rock_argillite_red", R, "red slate", "eco", **eco("rock.metamorphic.slate.solid.vswir.ward91")),
    E("rock_shale_brown", R, "brown and buff shale, chips", "eco", **eco("rock.sedimentary.shale.solid.all.phop")),
    E("rock_limestone_grey", R, "grey limestone, solid faces", "eco", **eco("rock.sedimentary.limestone.solid.vswir.ward6[69]", "rock.sedimentary.limestone.solid.vswir.ward7[014]", "rock.sedimentary.limestone.solid.all.ro3[359][037]*")),
    E("desert_varnish", R, "desert varnish", "splib", **splib("Desert_Varnish*")),
    E("lichen_yellowgreen", R, "*Xanthoparmelia* (yellow-green foliose)", "splib", **splib("Lichen_Xanthoparm*")),
    E("lichen_orange", R, "*Xanthoria* (orange)", "splib", **splib("Lichen_Xanthoria*")),
    E("lichen_bright_yellow", R, "*Acarospora* (bright yellow crust)", "splib", **splib("Lichen_Acaro*")),
    E("lichen_dark", R, "*Lecidea* (grey to dark crust)", "splib", **splib("Lichen_Lice*")),

    E("soil_valley_dry", S, "valley floor soils, dry (17 series: Saltair, Taylorsville, Bingham, ...)", "nrcs", [("soil", "valley|dry")]),
    E("soil_valley_wet", S, "valley floor soils, moist", "nrcs", [("soil", "valley|wet")]),
    E("soil_foothill_dry", S, "foothill and fan soils, dry (11 series: Harkers, Wallsburg, ...)", "nrcs", [("soil", "foothill|dry")]),
    E("soil_foothill_wet", S, "foothill and fan soils, moist", "nrcs", [("soil", "foothill|wet")]),
    E("soil_mountain_dry", S, "mountain soils, dry (9 series: Agassiz, Lucky Star, ...)", "nrcs", [("soil", "mountain|dry")]),
    E("soil_mountain_wet", S, "mountain soils, moist", "nrcs", [("soil", "mountain|wet")]),
    E("playa_mud_dry", S, "playa mud, dry (Stonewall Playa NV)", "splib", **splib("Stonewall_Playa*")),
    E("salt_clean", S, "clean salt powders (halite, thenardite): the bright limit of a salt crust, real ones hold mud", "splib", **splib("Halite_HS433.[1-4]*AREF*", "Thenardite_HS450*AREF*")),
    E("burnt_ground", S, "burnt ground surface", "splib", **splib("BurnArea*")),

    E("snow_fine", W, "pure snow, fine grains (modelled by the library below 2.08 um wavelength)", "eco", **eco("water.snow.finegranular")),
    E("snow_medium", W, "pure snow, medium grains", "eco", **eco("water.snow.mediumgranular")),
    E("snow_coarse", W, "pure snow, coarse grains", "eco", **eco("water.snow.coarsegranular")),
    E("snow_melting", W, "melting snow, clean to slush", "splib", **splib("Melting_snow_mSnw0[1345]_ASD*", "Melting_snow_mSnw01a_ASD*")),
    E("snow_slush", W, "slush over ground", "splib", **splib("Melting_snow_mSnw??_(slush)*")),
]
