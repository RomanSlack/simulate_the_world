"""S10: turn the cached soil, geology and literature numbers into one sieve curve
per site, split into size octaves, and write ../sites.json (read by the renderer).

Every number carries its provenance in sites.json ("src"). Data come from
fetch_soil.py's cache under $STW_DATA/raw/s10_soil/.

Representation (see README "Representation"):
  * A site is a stack of grain octaves d_o = d_max * 2^-o (b-axis diameter),
    from boulders down to very fine sand, plus aggregates (soil crumbs), litter
    and crust as extra "grain" kinds. Each octave has a conditional areal cover
    f_o: the fraction of the area not covered by coarser octaves that this
    octave covers (Delesse: areal fraction on a section = volume fraction).
  * The fine-earth matrix albedo is solved so that the cover-weighted mean of
    everything finer than 2 mm equals the measured OSD Munsell colour: the far
    field reproduces the measured soil colour by construction.

Usage: python3 -I derive_sites.py
"""

import json
import math
import os

DATA = os.environ.get("STW_DATA", "/data/stw")
RAW = os.path.join(DATA, "raw", "s10_soil")
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "sites.json")

# research 05, RMS height per octave (m), geometric mean over 4 windows
R05 = {
    "steep": {1: 0.047, 2: 0.098, 4: 0.20, 8: 0.43, 16: 0.92, 32: 1.8, 64: 3.7, 128: 9.8},
    "foothill": {1: 0.018, 2: 0.034, 4: 0.064, 8: 0.13, 16: 0.30, 32: 0.77, 64: 2.3, 128: 7.6},
    "fan": {1: 0.013, 2: 0.020, 4: 0.046, 8: 0.093, 16: 0.18, 32: 0.32, 64: 0.45, 128: 0.93},
}
# research 05 beta(1-4 m), used to extend one octave below 1 m (0.5-1 m band)
R05_BETA_1_4 = {"steep": 3.96, "foothill": 3.61, "fan": 3.09}

HUE_ANGLE = {"10R": 35.0, "2.5YR": 45.0, "5YR": 55.0, "7.5YR": 65.0, "10YR": 75.0, "2.5Y": 85.0, "5Y": 95.0, "5GY": 115.0, "5B": 240.0, "N": 0.0}


def munsell_to_linear_rgb(hue, value, chroma):
    """Approximate Munsell -> linear sRGB. Luminance is exact to the ASTM D1535
    value function; hue angle and chroma scale (C*ab ~ 5 x chroma) are
    approximations good to a few delta-E for soil hues (UNVERIFIED beyond that)."""
    v = value
    y = 1.1914 * v - 0.22533 * v**2 + 0.23352 * v**3 - 0.020484 * v**4 + 0.00081939 * v**5  # percent
    y = y / 100.0 / 1.0257  # ASTM Y is relative to MgO; normalise to perfect diffuser
    lstar = 116 * (y ** (1 / 3)) - 16 if y > 0.008856 else 903.3 * y
    c = 5.0 * chroma
    h = math.radians(HUE_ANGLE[hue])
    a, b = c * math.cos(h), c * math.sin(h)
    fy = (lstar + 16) / 116
    fx, fz = fy + a / 500, fy - b / 200

    def finv(t):
        return t**3 if t**3 > 0.008856 else (t - 16 / 116) / 7.787

    X, Y, Z = 0.95047 * finv(fx), finv(fy), 1.08883 * finv(fz)
    r = 3.2406 * X - 1.5372 * Y - 0.4986 * Z
    g = -0.9689 * X + 1.8758 * Y + 0.0415 * Z
    bb = 0.0557 * X - 0.2040 * Y + 1.0570 * Z
    return [round(max(0.0, x), 4) for x in (r, g, bb)], round(y, 4)


def post_albedo(value):
    """Post et al. 2000, SSSAJ 64:1027, broadband 0.3-2.8 um albedo of smooth fines."""
    return round(0.069 * value - 0.114, 4)


def load(name):
    with open(os.path.join(RAW, name + ".json")) as f:
        return json.load(f)


def soilgrids_0_5(site):
    g = load(f"{site}_soilgrids")["properties"]["layers"]
    return {l["name"]: l["depths"][0]["values"]["mean"] / l["unit_measure"]["d_factor"] for l in g}


def osd_a(series):
    d = load("osd_" + series)
    h = d["hz"][0]
    return {"series": series.upper(), "hz": h["hzname"], "dry": [h["matrix_dry_color_hue"], h["matrix_dry_color_value"], h["matrix_dry_color_chroma"]],
            "texture": h["texture_class"], "cf_class": h["cf_class"], "narrative": h["narrative"][:200]}


def weibull_cdf(d, d50, k):
    lam = d50 / (math.log(2) ** (1 / k))
    return 1 - math.exp(-((d / lam) ** k))


def fuller_cdf(d, dmax, n):
    return min(1.0, (d / dmax) ** n)


def octave_fractions(cdf, edges):
    """Volume fraction in each [lo, hi) b-axis band from a CDF."""
    return [max(0.0, cdf(hi) - cdf(lo)) for lo, hi in edges]


def frag_octaves(total_cover, cdf, d_top, d_min=0.002):
    """Rock-fragment octaves from a fragment GSD (volume) and total surface cover.
    Unconditional visible areal fraction of octave o = cover * v_o (Delesse);
    conditional cover f_o = that / (1 - sum of coarser unconditional fractions)."""
    ds, edges = [], []
    d = d_top
    while d >= d_min * 1.999:
        ds.append(d)
        edges.append((d / 2, d))
        d /= 2
    v = octave_fractions(cdf, edges)
    s = sum(v)
    v = [x / s for x in v] if s > 0 else v
    out, covered = [], 0.0
    for d, vo in zip(ds, v):
        u = total_cover * vo
        f = u / max(1e-6, 1 - covered)
        covered += u
        out.append((d, min(f, 0.92)))
    return out


def main():
    sites = {}
    common_sun = {"elev_deg": 42.0, "azim_deg": 215.0, "sun_irr": 3.0, "sky_irr": 0.55, "src": "fixed bench sun: 42 deg elevation from SSW; diffuse fraction of global horizontal 0.55 / (3.0 sin 42 + 0.55) = 0.21 (clear sky, UNVERIFIED typical). s04 tried 0.33 (Erbs et al. 1982 fraction 0.14): scored worse, reverted"}

    # ---------- talus: Broads Fork Twin Peaks cirque ----------
    sg = soilgrids_0_5("talus")
    starley = osd_a("starley")
    mat_rgb, mat_y = munsell_to_linear_rgb(*starley["dry"])
    talus_frag = frag_octaves(0.95, lambda d: weibull_cdf(d, 0.20, 1.3), 1.0, 0.002)
    lith_talus = [
        # Macrostrat: "Shale and siltstone of Big Cottonwood Formation: grayish red and olive green in upper part, brown or greenish gray in middle, blue gray in lower part"
        {"name": "grayish red siltstone", "munsell": ["10R", 4, 2], "p": 0.30},
        {"name": "olive/greenish gray shale", "munsell": ["5Y", 5, 2], "p": 0.20},
        {"name": "blue gray siltstone", "munsell": ["5B", 5, 1], "p": 0.20},
        {"name": "tan quartzite (Big Cottonwood Fm interbeds)", "munsell": ["10YR", 7, 2], "p": 0.30},
    ]
    for l in lith_talus:
        l["rgb"], l["Y"] = munsell_to_linear_rgb(*l["munsell"])
    oct_talus = []
    for d, f in talus_frag:
        oct_talus.append({"d": d, "kind": "rock", "f": round(f, 4), "h_ratio": 0.30, "angular": 0.9, "pe": 0.30, "elong": [0.55, 0.9], "bury": [0.0, 0.35],
                          "src": "Weibull d50 = 0.20 m, k = 1.3 (talus range 10-575 mm median b-axis, Weibull best fit: Verdian et al. 2021 ESurf 9:1073); platy shale/siltstone (Macrostrat); 95% fragment cover (SSURGO map unit 508207: Rock outcrop 90%)"})
    sand_talus = sg["sand"] / 100
    for d, share in [(0.0015, 0.08), (0.00075, 0.14), (0.000375, 0.20), (0.00019, 0.33), (0.0001, 0.25)]:
        oct_talus.append({"d": d, "kind": "sand", "f": round(sand_talus * share * 1.6, 4), "h_ratio": 0.25, "angular": 0.5, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.1, 0.4],
                          "src": f"SoilGrids sand {sg['sand']:.1f}% (0-5 cm), USDA subclass split typical for loam (UNVERIFIED; SDA unavailable)"})
    sites["talus"] = {
        "label": "Alpine talus, Broads Fork Twin Peaks cirque (40.6050 N, 111.7215 W, about 3,000 m)",
        "r05_class": "steep", "terrain_rms": R05["steep"], "beta_1_4": R05_BETA_1_4["steep"], "slope_deg": 34.0,
        "matrix": {"munsell": starley["dry"], "rgb": mat_rgb, "Y": mat_y, "post_albedo": post_albedo(starley["dry"][1]), "src": f"OSD {starley['series']} {starley['hz']} dry colour (alpine soil component of map unit 508207)", "micro": 0.15},
        "crumbs": {"d": 0.003, "f": 0.35, "src": "OSD Starley: strong fine granular structure (USDA fine granular 1-2 mm, medium 2-5 mm)"},
        "lith": lith_talus, "lichen": 0.18, "lichen_src": "crustose lichen cover on alpine talus about 10-30% (UNVERIFIED estimate)",
        "litter": None, "crust": 0.0,
        "octaves": oct_talus, "sun": common_sun,
        "data": {"soilgrids_0_5cm": sg, "osd": starley, "mapunit": load("talus_components")["muname"]},
    }

    # ---------- oak: Ferguson Canyon Gambel oak foothill ----------
    sg = soilgrids_0_5("oak")
    hades = osd_a("hades")
    agassiz = osd_a("agassiz")
    mat_rgb, mat_y = munsell_to_linear_rgb(*hades["dry"])
    oak_frag = frag_octaves(sg["cfvo"] / 100, lambda d: fuller_cdf(d, 0.25, 0.5), 0.25, 0.002)
    oct_oak = []
    # litter first (it lies on top of everything): Gambel oak leaves 7.6-15 cm long (FEIS / VT dendrology), litter depth 2.3 cm under oak (FEIS)
    oct_oak.append({"d": 0.11, "kind": "leaf", "f": 0.62, "h_ratio": 0.05, "angular": 0.0, "pe": 0.5, "elong": [0.45, 0.65], "bury": [0.0, 1.0],
                    "src": "Gambel oak leaf 7.6-15 cm long, 5-9 lobes (VT dendrology factsheet 315); litter 2.3 cm deep and 37,348 kg/ha under oak (Simonin 2000, FEIS)"})
    oct_oak.append({"d": 0.055, "kind": "leaf", "f": 0.45, "h_ratio": 0.05, "angular": 0.0, "pe": 0.5, "elong": [0.45, 0.7], "bury": [0.0, 1.0], "src": "small leaves and leaf fragments (estimate)"})
    oct_oak.append({"d": 0.16, "kind": "twig", "f": 0.06, "h_ratio": 0.03, "angular": 0.0, "pe": 0.5, "elong": [0.03, 0.06], "bury": [0.0, 0.5], "src": "fine woody litter (estimate)"})
    oct_oak.append({"d": 0.025, "kind": "leaf", "f": 0.30, "h_ratio": 0.06, "angular": 0.0, "pe": 0.5, "elong": [0.5, 0.9], "bury": [0.0, 1.0], "src": "fragmented leaf litter (estimate)"})
    for d, f in oak_frag:
        oct_oak.append({"d": d, "kind": "rock", "f": round(f, 4), "h_ratio": 0.30, "angular": 0.75, "pe": 0.35, "elong": [0.55, 0.9], "bury": [0.2, 0.6],
                        "src": f"SoilGrids cfvo {sg['cfvo']:.1f}% (0-5 cm) as surface cover; Fuller n = 0.5, D = 0.25 m (OSD Agassiz very cobbly); Big Cottonwood Fm lithology (Macrostrat)"})
    sand_oak = sg["sand"] / 100
    for d, share in [(0.0015, 0.06), (0.00075, 0.12), (0.000375, 0.20), (0.00019, 0.34), (0.0001, 0.28)]:
        oct_oak.append({"d": d, "kind": "sand", "f": round(sand_oak * share * 1.6, 4), "h_ratio": 0.25, "angular": 0.5, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.1, 0.4],
                        "src": f"SoilGrids sand {sg['sand']:.1f}%, typical loam subclass split (UNVERIFIED)"})
    sites["oak"] = {
        "label": "Gambel oak foothill slope, Ferguson Canyon (40.6420 N, 111.7720 W)",
        "r05_class": "foothill", "terrain_rms": R05["foothill"], "beta_1_4": R05_BETA_1_4["foothill"], "slope_deg": 28.0,
        "matrix": {"munsell": hades["dry"], "rgb": mat_rgb, "Y": mat_y, "post_albedo": post_albedo(hades["dry"][1]), "src": f"OSD {hades['series']} {hades['hz']} dry colour (50% of map unit 508180, ecological site Mountain Loam (oak))", "micro": 0.2},
        "crumbs": {"d": 0.0015, "f": 0.45, "src": "OSD Hades: weak fine subangular blocky parting to weak fine granular"},
        "lith": lith_talus, "lichen": 0.05, "lichen_src": "estimate",
        "litter": {"leaf_munsell": [["7.5YR", 4, 4], ["10YR", 5, 4], ["5YR", 3, 3], ["10YR", 6, 3]], "src": "dry oak leaf colours, estimate (UNVERIFIED)"},
        "crust": 0.0,
        "octaves": oct_oak, "sun": common_sun,
        "data": {"soilgrids_0_5cm": sg, "osd": [hades, agassiz], "mapunit": load("oak_components")["muname"]},
    }
    for lm in sites["oak"]["litter"]["leaf_munsell"]:
        pass

    # ---------- fan: Little Cottonwood Canyon mouth ----------
    sg = soilgrids_0_5("fan")
    harkers = osd_a("harkers")
    mat_rgb, mat_y = munsell_to_linear_rgb(*harkers["dry"])
    fan_frag = frag_octaves(min(0.9, sg["cfvo"] / 100 * 1.5), lambda d: fuller_cdf(d, 0.6, 0.45), 0.5, 0.002)
    lith_fan = [
        {"name": "Little Cottonwood quartz monzonite (light gray, speckled)", "munsell": ["N", 7, 0], "p": 0.6, "speckle": 1.0},
        {"name": "Big Cottonwood quartzite (tan to maroon)", "munsell": ["10YR", 6, 2], "p": 0.25},
        {"name": "grayish red siltstone", "munsell": ["10R", 4, 2], "p": 0.15},
    ]
    for l in lith_fan:
        l["rgb"], l["Y"] = munsell_to_linear_rgb(*l["munsell"])
    oct_fan = []
    oct_fan.append({"d": 0.09, "kind": "leaf", "f": 0.10, "h_ratio": 0.05, "angular": 0.0, "pe": 0.5, "elong": [0.45, 0.65], "bury": [0.0, 1.0], "src": "sparse oak litter (ecological site Mountain Loam (oak)); cover estimate"})
    for d, f in fan_frag:
        oct_fan.append({"d": d, "kind": "rock", "f": round(f, 4), "h_ratio": 0.32, "angular": 0.25, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.15, 0.5],
                        "src": f"SoilGrids cfvo {sg['cfvo']:.1f}% x 1.5 surface lag enrichment (UNVERIFIED factor); Fuller n = 0.45 (FHWA), D = 0.6 m; Pinedale outwash 'poorly sorted gravel and sand' (Macrostrat); rounded (fluvial)"})
    sand_fan = sg["sand"] / 100
    for d, share in [(0.0015, 0.10), (0.00075, 0.16), (0.000375, 0.22), (0.00019, 0.30), (0.0001, 0.22)]:
        oct_fan.append({"d": d, "kind": "sand", "f": round(sand_fan * share * 1.6, 4), "h_ratio": 0.25, "angular": 0.4, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.1, 0.4],
                        "src": f"SoilGrids sand {sg['sand']:.1f}%, outwash-leaning subclass split (UNVERIFIED)"})
    sites["fan"] = {
        "label": "Alluvial fan, Little Cottonwood Canyon mouth (40.5780 N, 111.7900 W)",
        "r05_class": "fan", "terrain_rms": R05["fan"], "beta_1_4": R05_BETA_1_4["fan"], "slope_deg": 8.0,
        "matrix": {"munsell": harkers["dry"], "rgb": mat_rgb, "Y": mat_y, "post_albedo": post_albedo(harkers["dry"][1]), "src": f"OSD {harkers['series']} {harkers['hz']} dry colour (90% of map unit 482911, alluvial fans)", "micro": 0.2},
        "crumbs": {"d": 0.003, "f": 0.5, "src": "OSD Harkers: moderate medium granular (2-5 mm) parting to fine granular"},
        "lith": lith_fan, "lichen": 0.08, "lichen_src": "estimate",
        "litter": {"leaf_munsell": [["7.5YR", 4, 4], ["10YR", 5, 4], ["5YR", 3, 3], ["10YR", 6, 3]], "src": "dry oak leaf colours, estimate (UNVERIFIED)"},
        "crust": 0.06, "crust_src": "biological soil crust patches; low cover expected under oak (Belnap et al. 2001: rolling crusts in the northern Great Basin); estimate",
        "octaves": oct_fan, "sun": common_sun,
        "data": {"soilgrids_0_5cm": sg, "osd": harkers, "mapunit": load("fan_components")["muname"], "geology": load("fan_macrostrat")["success"]["data"][0]["name"]},
    }

    for s in sites.values():
        c = s["crumbs"]
        s["octaves"].append({"d": c["d"], "kind": "crumb", "f": c["f"], "h_ratio": 0.35, "angular": 0.2, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.1, 0.5], "src": c["src"]})
        s["octaves"].append({"d": c["d"] / 2, "kind": "crumb", "f": c["f"] * 0.8, "h_ratio": 0.35, "angular": 0.2, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.1, 0.5], "src": c["src"]})
        if s.get("crust", 0) > 0:
            s["octaves"].append({"d": 0.012, "kind": "crust", "f": 0.7, "h_ratio": 0.25, "angular": 0.0, "pe": 0.5, "elong": [0.6, 0.95], "bury": [0.0, 0.3], "mask": s["crust"], "src": s["crust_src"]})
        if s.get("litter"):
            s["litter"]["leaf_rgb"] = [munsell_to_linear_rgb(*m)[0] for m in s["litter"]["leaf_munsell"]]
        s["octaves"].sort(key=lambda o: (-o["d"]))
    with open(OUT, "w") as f:
        json.dump({"schema": "s10.sites/1", "generated_by": "py/derive_sites.py", "sites": sites}, f, indent=1)
    for k, s in sites.items():
        print(k, s["matrix"]["munsell"], "Y", s["matrix"]["Y"], "post", s["matrix"]["post_albedo"])
        for o in s["octaves"]:
            print(f"   {o['kind']:5s} d={o['d']*1000:8.2f} mm  f={o['f']:.3f}")


if __name__ == "__main__":
    main()
