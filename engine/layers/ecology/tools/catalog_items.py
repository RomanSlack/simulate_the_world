"""Write STAC catalog items (pipeline/catalog/items/) for every source ecology-0003 read, from the
download manifest $STW_DATA/raw/ecology/manifest.jsonl. Rerunnable.

    /data/stw/tools/venv-eco/bin/python -I layers/ecology/tools/catalog_items.py
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import AOI, MANIFEST, REPO  # noqa: E402

ITEMS = REPO / "pipeline" / "catalog" / "items"
USGS_POL = "https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits"
USDA_POL = "https://www.usda.gov/policies-and-links (US Government work, 17 U.S.C. 105)"
LF_META = "$STW_DATA/raw/landfire/models/LC16_BPS_200.xml (accconst None, useconst None)"
REGION = [-113.6, 39.3, -110.5, 41.9]
AIM_BOX = [-113.5, 39.8, -111.4, 41.3]


def nodatum(why, hf="none", crs="none", reg="none"):
    return {"horizontal_frame": hf, "horizontal_crs": crs, "coordinate_epoch": "unspecified",
            "vertical_datum": "none", "geoid_model": "none", "pixel_registration": reg,
            "sources": {"horizontal_frame": why, "horizontal_crs": why, "vertical_datum": why,
                        "geoid_model": why, "pixel_registration": why}}


ALBERS = {"horizontal_frame": "NAD83", "horizontal_crs": "NAD83 / Conus Albers (EPSG:5070 parameters)",
          "coordinate_epoch": "plate-fixed", "vertical_datum": "none", "geoid_model": "none",
          "pixel_registration": "area",
          "sources": {"horizontal_frame": "GeoTIFF WKT (NAD83, North_American_Datum_1983)",
                      "horizontal_crs": "GeoTIFF WKT 'NAD83 / Conus Albers'",
                      "vertical_datum": "class raster, no heights", "geoid_model": "class raster, no heights",
                      "pixel_registration": "GeoTIFF AREA_OR_POINT=Area"}}

SOURCES = [
    dict(id="landfire-lf2016-bps-conus", match="lf2016_bps/", bbox=[-125, 24, -66, 50],
         title="LANDFIRE LF 2016 Remap Biophysical Settings (CONUS; carried unchanged as LF 2020 and LF 2023 BpS), 30 m",
         product="vegetation-potential", collected=["2016-01-01", "2020-12-31"], published="2020-10-01",
         lic="pd", license="US Government work (USGS EROS / USFS); metadata access and use constraints: None",
         license_source=USGS_POL + " ; " + LF_META, attribution="LANDFIRE, U.S. Department of the Interior, Geological Survey, and U.S. Department of Agriculture",
         datum=ALBERS),
    dict(id="landfire-bps-models-conus", match="landfire/models/", bbox=[-125, 24, -66, 50],
         title="LANDFIRE BpS models: Reference Condition Table (Aug 2020), succession-class mapping rules (2023-09-26), BpS descriptions CONUS-HI (Jan 2023), LF16 BpS attribute table",
         product="vegetation-potential", collected=["2016-01-01", "2023-09-26"], published="2023-09-26",
         lic="pd",
         license=("No access or use constraints (model metadata: Access_Constraints None, Metadata_Use_Constraints None). "
                  "Produced by The Nature Conservancy for the federal LANDFIRE program; ecology uses only factual values "
                  "(percentages, ranges, species names). Judgement call, flagged: not an explicit public-domain statement."),
         license_source="$STW_DATA/raw/landfire/models/bps_description_metadata_20241102.zip",
         attribution="LANDFIRE. 2020. Biophysical settings models and descriptions. USDA Forest Service; US Department of the Interior; USGS; The Nature Conservancy",
         datum=nodatum("aspatial tables and documents")),
    dict(id="nlcd-2021-landcover-aoi", match="ecology/nlcd/", bbox=list(AOI),
         title="NLCD 2021 Land Cover L48 (MRLC WCS window over the Dive AOI); evaluation only (developed/cultivated check)",
         product="landcover", collected=["2021-01-01", "2021-12-31"], published="2023-06-30",
         lic="pd", license="US Government work (USGS / MRLC), public domain", license_source="https://www.mrlc.gov/data ; " + USGS_POL,
         attribution="U.S. Geological Survey, National Land Cover Database 2021", datum=ALBERS),
    dict(id="gnatsgo-2020-mukey-aoi", match="ecology/gnatsgo/", bbox=list(AOI),
         title="NRCS gNATSGO July 2020 map unit key raster, 10 m (Microsoft Planetary Computer gnatsgo-rasters), AOI windows",
         product="soil-survey", collected=["2020-07-01", "2020-07-31"], published="2020-07-31",
         lic="pd", license="US Government work (USDA NRCS); Planetary Computer collection licence CC0-1.0",
         license_source="https://planetarycomputer.microsoft.com/api/stac/v1/collections/gnatsgo-rasters (license: CC0-1.0)",
         attribution="Soil Survey Staff, Gridded National Soil Survey Geographic (gNATSGO) Database, USDA NRCS",
         datum=dict(ALBERS, horizontal_crs="EPSG:5070", sources=dict(ALBERS["sources"], horizontal_crs="COG CRS EPSG:5070"))),
    dict(id="nrcs-sda-components-aoi", match="ecology/sda/", bbox=list(AOI),
         title="NRCS Soil Data Access: mapunit, component, coecoclass (ecological site), coeplants (reference production by species) and coforprod for the 616 AOI map units",
         product="soil-survey", collected=["2026-12-11", "2026-12-11"], published="2026-12-11",
         lic="pd", license="US Government work (USDA NRCS), public domain", license_source=USDA_POL,
         attribution="Soil Survey Staff, Natural Resources Conservation Service, USDA. Soil Survey Geographic (SSURGO) Database, Soil Data Access",
         datum=nodatum("tabular, keyed by mukey/cokey")),
    dict(id="usgs-3dep-13-n41w112-n41w113", match="ecology/3dep13/", bbox=[-113.0, 40.0, -111.0, 41.0],
         title="USGS 3DEP 1/3 arc-second DEM tiles n41w112 and n41w113 (elevation and aspect statistics per community only)",
         product="dem-ancillary", collected=["1999-01-01", "2024-12-31"], published="2024-12-31",
         lic="pd", license="US Government work (USGS), public domain", license_source=USGS_POL,
         attribution="U.S. Geological Survey, 3D Elevation Program",
         datum={"horizontal_frame": "NAD83 (realization per source project)", "horizontal_crs": "EPSG:4269",
                "coordinate_epoch": "plate-fixed", "vertical_datum": "NAVD88", "geoid_model": "mixed (per source project)",
                "pixel_registration": "area",
                "sources": {"horizontal_frame": "USGS 3DEP 1/3 arc-second product description (seamless NAD83)",
                            "horizontal_crs": "GeoTIFF EPSG:4269", "vertical_datum": "USGS 3DEP product description (NAVD88)",
                            "geoid_model": "seamless mosaic of projects with different geoids; used only at metre tolerance",
                            "pixel_registration": "GeoTIFF AREA_OR_POINT=Area"}}),
    dict(id="usfs-fia-datamart-ut", match="ecology/fia/", bbox=[-114.05, 37.0, -109.04, 42.0],
         title="USFS FIA DataMart, Utah: PLOT, COND, TREE, SEEDLING, P2VEG_SUBPLOT_SPP, REF_SPECIES (plot coordinates perturbed up to about 1 mile)",
         product="vegetation-plots", collected=["2000-01-01", "2026-12-11"], published="2026-12-11",
         lic="pd", license="US Government work (USDA Forest Service), public domain", license_source=USDA_POL + " ; https://research.fs.usda.gov/programs/fia",
         attribution="USDA Forest Service, Forest Inventory and Analysis Program, FIA DataMart",
         datum=nodatum("FIA public coordinates are NAD83 lat/lon, perturbed; compared per community only", hf="NAD83", crs="EPSG:4269")),
    dict(id="blm-aim-species-wasatch", match="ecology/aim/", bbox=AIM_BOX,
         title="BLM AIM Terrestrial Species Indicators (TerrADat + LMF), public feature service, box around the AOI",
         product="vegetation-plots", collected=["2011-01-01", "2026-12-11"], published="2026-12-11",
         lic="pd", license="US Government work (DOI BLM AIM program), public data service",
         license_source="https://services1.arcgis.com/KbxwQRRfWyEYLgp4/arcgis/rest/services/BLM_Natl_AIM_Terrestrial_Species_Indicators_Public/FeatureServer",
         attribution="US Department of the Interior, Bureau of Land Management, Assessment, Inventory, and Monitoring (AIM) Program",
         datum=nodatum("ArcGIS query outSR=4326", hf="WGS84", crs="EPSG:4326", reg="point")),
    dict(id="kew-wcvp-v16", match="ecology/wcvp/", bbox=[-180, -90, 180, 90],
         title="World Checklist of Vascular Plants (WCVP) version 16: names and distributions (native or introduced per TDWG area)",
         product="taxonomy", collected=["2026-06-04", "2026-06-04"], published="2026-06-04",
         lic="cc-by", license="CC BY 3.0", license_source="$STW_DATA/raw/ecology/wcvp/wcvp.zip README_WCVP.xlsx (Licensed under http://creativecommons.org/licenses/by/3.0)",
         attribution="WCVP (2026). World Checklist of Vascular Plants, version 16. Facilitated by the Royal Botanic Gardens, Kew. Published on the Internet; http://wcvp.science.kew.org/",
         datum=nodatum("taxonomic checklist, no coordinates")),
]


def main():
    recs = [json.loads(x) for x in MANIFEST.read_text().splitlines() if x.strip()]
    for s in SOURCES:
        assets = {}
        for r in recs:
            if s["match"] in r["path"]:
                name = Path(r["path"]).name
                assets[name] = {"href": r["url"], "stw:local_path": r["path"], "file:size": int(r["bytes"]),
                                "file:checksum_sha256": r["sha256"], "roles": ["data"]}
        b = s["bbox"]
        doc = {"type": "Feature", "stac_version": "1.0.0", "id": s["id"], "bbox": b,
               "geometry": {"type": "Polygon", "coordinates": [[[b[0], b[1]], [b[2], b[1]], [b[2], b[3]],
                                                                 [b[0], b[3]], [b[0], b[1]]]]},
               "properties": {"title": s["title"], "stw:product": s["product"], "stw:hydro_flattened": None,
                              "stw:collected": s["collected"], "stw:published": s["published"],
                              "stw:license_class": s["lic"], "stw:license": s["license"],
                              "stw:license_source": s["license_source"], "stw:attribution": s["attribution"],
                              "stw:datum": s["datum"], "stw:used_by": "ecology-0003"},
               "assets": assets}
        (ITEMS / f"{s['id']}.json").write_text(json.dumps(doc, indent=1) + "\n")
        print(s["id"], len(assets), "assets")


if __name__ == "__main__":
    main()
