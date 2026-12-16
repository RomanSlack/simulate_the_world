"""Write the catalog items under pipeline/catalog/items from the raw store and the S4 / studies
download manifests (task data-pipeline-0002). Rerunnable: checksums of files that a manifest
already records are reused, others are computed. Datum and license fields below cite the
document each value was read from; nothing is taken from a GeoTIFF header alone.

    python -I pipeline/run.py catalog.seed
"""
import hashlib
import json
from pathlib import Path

from .. import RAW, STW
from . import ITEMS, manifest_item_from_jsonl

S4M = RAW / "s4_manifest.json"
STM = RAW / "studies_manifest.json"
COP_LIC = "https://dataspace.copernicus.eu/sites/default/files/media/files/2025-06/copernicus_contributing_mission_data_access_v2_cop_dem_licenses.pdf"
COP_LIC_LOCAL = "$STW_DATA/raw/copernicus_glo90/meta/cop_dem_licenses_v2.pdf"
USGS_LIC = "https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits"
HB = "https://spacedata.copernicus.eu/documents/20123/122407/GEO1988-CopernicusDEM-SPE-002_ProductHandbook_I5.0+%281%29.pdf"


def _sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def _known():
    k = {}
    for m in (S4M, STM):
        if m.exists():
            for path, r in json.loads(m.read_text()).items():
                k[str(Path(path).resolve())] = r
    return k


KNOWN = _known()


def asset(path, url, roles=("data",), **extra):
    p = Path(path)
    r = KNOWN.get(str(p.resolve()))
    sha = r["sha256"] if r else _sha(p)
    size = p.stat().st_size
    if r and int(r["bytes"]) != size:
        raise ValueError(f"{p}: size {size} differs from manifest {r['bytes']}")
    a = {"href": url, "stw:local_path": str(p).replace(str(STW), "$STW_DATA"), "file:size": size,
         "file:checksum_sha256": sha, "roles": list(roles)}
    a.update(extra)
    return a


def feature(id_, bbox, props, assets=None):
    d = {"type": "Feature", "stac_version": "1.0.0", "id": id_, "bbox": bbox,
         "geometry": {"type": "Polygon", "coordinates": [[[bbox[0], bbox[1]], [bbox[2], bbox[1]],
                      [bbox[2], bbox[3]], [bbox[0], bbox[3]], [bbox[0], bbox[1]]]]},
         "properties": props, "assets": assets or {}}
    return d


COP_DATUM = {
    "horizontal_frame": "WGS84(G1150)", "horizontal_crs": "EPSG:4326",
    "coordinate_epoch": 2013.0, "vertical_datum": "EGM2008", "geoid_model": "EGM2008",
    "pixel_registration": "point", "units": "m",
    "horizontal_residual_m": 0.2,
    "note": "Epoch 2013.0 is the approximate middle of the TanDEM-X acquisitions (Dec 2010 to Jan 2015). "
            "The WGS84(G1150) epoch-2013 to ITRF2020 epoch-2020.0 difference (plate motion about 2.5 cm/yr "
            "over 7 years plus centimetre frame offsets, at most about 0.2 m) is recorded, not applied.",
    "sources": {
        "horizontal_frame": "tile XML (Copernicus_DSM_10_N40_00_W112_00.xml, Copernicus_DSM_30_N40_00_W112_00.xml) and the Copernicus DEM Product Handbook " + HB,
        "horizontal_crs": "tile XML and GeoTIFF EPSG:4326",
        "vertical_datum": "tile XML: EGM2008 heights; Product Handbook " + HB,
        "geoid_model": "Product Handbook " + HB,
        "pixel_registration": "GeoTIFF AREA_OR_POINT=Point, verified by spike S4 (posts on whole arc-seconds; reading as area costs about 19 m, spikes/s4-earth-data/README.md)",
    },
}


def nad83_datum(geoid, src_vertical, src_geoid):
    return {
        "horizontal_frame": "NAD83(2011)", "horizontal_crs": "EPSG:6341",
        "coordinate_epoch": "plate-fixed", "vertical_datum": "NAVD88", "geoid_model": geoid,
        "pixel_registration": "area", "units": "m",
        "sources": {
            "horizontal_frame": src_vertical,
            "horizontal_crs": "GeoTIFF EPSG:26912 (NAD83 / UTM 12N; realization from the project report)",
            "vertical_datum": src_vertical,
            "geoid_model": src_geoid,
            "pixel_registration": "GeoTIFF AREA_OR_POINT=Area; USGS 3DEP 1 m DEM product specification (pixel-is-area, corners on whole metres)",
        },
    }


def items():
    out = []
    # --- Copernicus GLO-30, the S4 tile and the neighbours another agent fetched ---------
    g30 = RAW / "copernicus_glo30"
    assets = {}
    for p in sorted(g30.glob("Copernicus_DSM_COG_10_*.tif")) + [g30 / "Copernicus_DSM_10_N40_00_W112_00.xml"]:
        stem = p.name.replace("Copernicus_DSM_COG_10_", "").replace(".tif", "")
        d = p.name.replace("_DEM.tif", "_DEM").replace("_FLM.tif", "_DEM").replace("_EDM.tif", "_DEM")
        if p.suffix == ".xml":
            url = "https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N40_00_W112_00_DEM/Copernicus_DSM_10_N40_00_W112_00.xml"
        elif p.name.endswith("_DEM.tif"):
            url = f"https://copernicus-dem-30m.s3.amazonaws.com/{d}/{p.name}"
        else:
            url = f"https://copernicus-dem-30m.s3.amazonaws.com/{p.name.replace('_FLM.tif', '_DEM').replace('_EDM.tif', '_DEM')}/AUXFILES/{p.name}"
        assets[stem] = asset(p, url, ("data",) if p.name.endswith("_DEM.tif") else ("metadata",))
    assets["tile_list"] = asset(g30 / "meta/tileList.txt", "https://copernicus-dem-30m.s3.amazonaws.com/tileList.txt", ("metadata",))
    assets["licence"] = asset(STW / "raw/copernicus_glo90/meta/cop_dem_licenses_v2.pdf", COP_LIC, ("license",))
    out.append(feature("copernicus-glo30-utah", [-113.0, 39.0, -110.0, 42.0], {
        "title": "Copernicus DEM GLO-30 (COP-DEM-GLO-30-F), 1 x 1 degree tiles around the Salt Lake Valley",
        "stw:product": "dsm", "stw:hydro_flattened": True,
        "stw:collected": ["2010-12-01", "2015-01-31"], "stw:published": "2022-05-09",
        "stw:license_class": "cc-by",
        "stw:license": "Licence for COP-DEM-GLO-30-F Global 30m Full, Free & Open: reproduction, distribution, communication to the public, adaptation, free of charge, with notice and liability disclaimer (Art. 4 and 6)",
        "stw:license_source": COP_LIC,
        "stw:attribution": "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved",
        "stw:attribution_notice": "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30.",
        "stw:vertical_sigma_m": 1.23, "stw:vertical_sigma_source": "spike S4: NMAD 1.23 m vs lidar on open valley ground (spikes/s4-earth-data/README.md)",
        "stw:datum": COP_DATUM,
    }, assets))

    # --- Copernicus GLO-90 global (asset manifest written by pipeline.ingest.glo90) -------
    man = RAW / "copernicus_glo90/manifest.jsonl"
    meta = RAW / "copernicus_glo90/meta"
    props = {
        "title": "Copernicus DEM GLO-90 (COP-DEM-GLO-90-F), global, DEM layer",
        "stw:product": "dsm", "stw:hydro_flattened": True,
        "stw:collected": ["2010-12-01", "2015-01-31"], "stw:published": "2022-05-09",
        "stw:license_class": "cc-by",
        "stw:license": "Licence for COP-DEM-GLO-90-F Global 90m Full, Free & Open (Licence for the use of the Copernicus WorldDEM-90): reproduction, distribution, communication to the public, adaptation, free of charge, with notice and liability disclaimer (Art. 4 and 6). Note: the eula_F.pdf shipped in the AWS bucket is the restricted GLO-30-R / EEA-10-R licence, not this one.",
        "stw:license_source": COP_LIC,
        "stw:attribution": "produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved",
        "stw:attribution_notice": "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-90.",
        "stw:vertical_sigma_m": 1.23, "stw:vertical_sigma_source": "spike S4 GLO-30 NMAD on open ground; GLO-90 is the same TanDEM-X data at coarser posting (not separately measured)",
        "stw:datum": dict(COP_DATUM),
    }
    if man.exists():
        sha, n, b = manifest_item_from_jsonl(man)
        props["stw:asset_manifest"] = {"path": "$STW_DATA/raw/copernicus_glo90/manifest.jsonl", "subdir": "tiles",
                                       "sha256": sha, "count": n, "bytes": b,
                                       "listing": "$STW_DATA/raw/copernicus_glo90/listing.jsonl",
                                       "verification": "byte count and S3 ETag (single-part MD5) checked per tile before rename"}
    out.append(feature("copernicus-glo90", [-180.0, -90.0, 180.0, 90.0], props, {
        "licence": asset(meta / "cop_dem_licenses_v2.pdf", COP_LIC, ("license",)),
        "bucket_eula": asset(meta / "eula_F.pdf", "https://copernicus-dem-90m.s3.amazonaws.com/Copernicus_DSM_COG_30_N40_00_W112_00_DEM/INFO/eula_F.pdf", ("metadata",)),
        "tile_xml": asset(meta / "Copernicus_DSM_30_N40_00_W112_00.xml", "https://copernicus-dem-90m.s3.amazonaws.com/Copernicus_DSM_COG_30_N40_00_W112_00_DEM/Copernicus_DSM_30_N40_00_W112_00.xml", ("metadata",)),
    }))

    # --- USGS 3DEP 1 m, three collections on tile x43y450 ----------------------------------
    d3 = RAW / "usgs_3dep_1m"
    tnm = "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation"
    bbox_x43 = [-111.83, 40.53, -111.70, 40.65]
    common = {"stw:product": "dtm", "stw:hydro_flattened": True, "stw:license_class": "pd",
              "stw:license": "Public domain (US Government work, USGS 3DEP)", "stw:license_source": USGS_LIC,
              "stw:attribution": "U.S. Geological Survey 3D Elevation Program 1 m DEM"}
    r2020 = f"{tnm}/metadata/UT_StatewideNCentral_2020_A20/UT_StatewideNCentral_2_2020/reports/"
    out.append(feature("usgs-3dep-1m-ut-statewide-ncentral-2020", bbox_x43, dict(common, **{
        "title": "USGS 3DEP 1 m DEM, UT_StatewideNCentral_2020_A20 (QL1), tile x43y450",
        "stw:collected": ["2020-04-01", "2020-08-31"], "stw:published": "2021",
        "stw:vertical_sigma_m": 0.1, "stw:vertical_sigma_source": "QL1 specification RMSEz <= 10 cm (USGS Lidar Base Specification)",
        "stw:datum": nad83_datum("GEOID12B", r2020 + "USGS_UT_StatewideNCentral_2_2020_FINAL_DEM_Report.txt (COMPD_CS)",
                                 r2020 + "AGRC2020_QL1_FinalReport.pdf (GEOID12B) and the DEM report COMPD_CS"),
    }), {
        "dem": asset(d3 / "USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif", f"{tnm}/1m/Projects/UT_StatewideNCentral_2020_A20/TIFF/USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif"),
        "dem_report": asset(d3 / "meta/USGS_UT_StatewideNCentral_2_2020_FINAL_DEM_Report.txt", r2020 + "USGS_UT_StatewideNCentral_2_2020_FINAL_DEM_Report.txt", ("metadata",)),
        "project_report": asset(d3 / "meta/AGRC2020_QL1_FinalReport.pdf", r2020 + "AGRC2020_QL1_FinalReport.pdf", ("metadata",)),
    }))
    s4 = json.loads(S4M.read_text())

    def url_of(p):
        return s4[str(p)]["url"]
    out.append(feature("usgs-3dep-1m-ut-2023-saltlakeco", bbox_x43, dict(common, **{
        "title": "USGS 3DEP 1 m DEM, UT_2023SaltLakeCo_C24, tile x43y450",
        "stw:collected": ["2023-10-01", "2023-11-30"], "stw:published": "2024",
        "stw:vertical_sigma_m": 0.1, "stw:vertical_sigma_source": "QL1/QL2 specification RMSEz <= 10 cm (USGS Lidar Base Specification)",
        "stw:datum": nad83_datum("GEOID18", url_of(d3 / "meta/USGS_UT_2023_SaltLakeCo_1_C24_FINAL_DEM_Report.txt"),
                                 url_of(d3 / "meta/Salt_Lake_Valley_DEM_Metadata.xml") + " (vendor XML altdatum: GEOID18)"),
    }), {
        "dem": asset(d3 / "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif", url_of(d3 / "USGS_1M_12_x43y450_UT_2023SaltLakeCo_C24.tif")),
        "dem_report": asset(d3 / "meta/USGS_UT_2023_SaltLakeCo_1_C24_FINAL_DEM_Report.txt", url_of(d3 / "meta/USGS_UT_2023_SaltLakeCo_1_C24_FINAL_DEM_Report.txt"), ("metadata",)),
        "vendor_xml": asset(d3 / "meta/Salt_Lake_Valley_DEM_Metadata.xml", url_of(d3 / "meta/Salt_Lake_Valley_DEM_Metadata.xml"), ("metadata",)),
    }))
    wf = RAW / "ugrc_wasatch_2013_0p5m/meta/WF_Report.pdf"
    wf_url = "https://geology.utah.gov/docs/lidar/pdf/WF_Report.pdf"
    out.append(feature("usgs-3dep-1m-ut-wasatch-l4-2013", bbox_x43, dict(common, **{
        "title": "USGS 3DEP 1 m DEM, UT_Wasatch_L4_2013 (2013-2014 Wasatch Front QL1 collection), tile x43y450",
        "stw:collected": ["2013-10-18", "2014-03-22"], "stw:published": "2015",
        "stw:vertical_sigma_m": 0.1, "stw:vertical_sigma_source": "QL1 specification RMSEz <= 10 cm",
        "stw:datum": nad83_datum("GEOID12A", wf_url + " (Quantum Spatial/WSI 2014 report: NAD83(2011), NAVD88)",
                                 wf_url + " (report: 'NAVD88 by applying a Geoid 12A correction'); the tile XML names NAVD88 only"),
    }), {
        "dem": asset(d3 / "USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif", f"{tnm}/1m/Projects/UT_Wasatch_L4_2013/TIFF/USGS_one_meter_x43y450_UT_Wasatch_L4_2013.tif"),
        "tile_xml": asset(d3 / "meta/USGS_one_meter_x43y450_UT_Wasatch_L4_2013_meta.xml", f"{tnm}/1m/Projects/UT_Wasatch_L4_2013/metadata/USGS_one_meter_x43y450_UT_Wasatch_L4_2013_meta.xml", ("metadata",)),
        "project_report": asset(wf, wf_url, ("metadata",)),
    }))

    # --- UGRC / UGS 0.5 m windows (license unverified) -----------------------------------
    st = json.loads(STM.read_text())
    ua = {}
    for path, r in sorted(st.items()):
        if "ugrc_wasatch_2013_0p5m" in path:
            p = Path(path)
            ua[p.stem] = asset(p, r["url"])
    ua["project_report"] = asset(wf, wf_url, ("metadata",))
    out.append(feature("ugrc-wasatch-2013-0p5m", [-112.0, 40.0, -111.6, 41.0], {
        "title": "UGS/UGRC 2013-2014 Wasatch Front lidar 0.5 m bare earth, windows read from OpenTopography's public VRT",
        "stw:product": "dtm", "stw:hydro_flattened": True,
        "stw:collected": ["2013-10-18", "2014-05-31"], "stw:published": "2014-09-17",
        "stw:license_class": "unverified",
        "stw:license": "Not stated on the UGRC or OpenTopography pages read on 2026-12-10; research profile only until verified",
        "stw:license_source": "https://gis.utah.gov/products/sgid/elevation/lidar/ (no license statement found)",
        "stw:attribution": "Utah Geological Survey and Utah Geospatial Resource Center, 2013-2014 Wasatch Front lidar (Quantum Spatial), via OpenTopography https://doi.org/10.5069/G9TH8JNQ",
        "stw:vertical_sigma_m": 0.1, "stw:vertical_sigma_source": "QL1 specification RMSEz <= 10 cm",
        "stw:datum": nad83_datum("GEOID12A", wf_url, wf_url + " ('NAVD88 by applying a Geoid 12A correction')"),
    }, ua))

    # --- land cover --------------------------------------------------------------------
    wc = RAW / "esa_worldcover/worldcover2021_aoi_x43y450.tif"
    out.append(feature("esa-worldcover-2021-x43y450", [-111.86, 40.54, -111.68, 40.67], {
        "title": "ESA WorldCover 2021 v200, window over tile x43y450",
        "stw:product": "landcover", "stw:hydro_flattened": None,
        "stw:collected": ["2021-01-01", "2021-12-31"], "stw:published": "2022-10-28",
        "stw:license_class": "cc-by", "stw:license": "CC BY 4.0",
        "stw:license_source": "https://esa-worldcover.org/en/data-access",
        "stw:attribution": "© ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium",
        "stw:datum": {"horizontal_frame": "WGS84", "horizontal_crs": "EPSG:4326", "coordinate_epoch": "unspecified",
                      "vertical_datum": "none", "geoid_model": "none", "pixel_registration": "area",
                      "sources": {"horizontal_frame": "WorldCover product user manual v2.0", "horizontal_crs": "GeoTIFF EPSG:4326",
                                  "vertical_datum": "class raster, no heights", "geoid_model": "class raster, no heights",
                                  "pixel_registration": "GeoTIFF AREA_OR_POINT=Area"}},
    }, {"window": asset(wc, KNOWN[str(wc)]["url"])}))

    # --- geoid grids ---------------------------------------------------------------------
    pd_reason = "US Government work (17 U.S.C. 105), public domain in the US; the redistributor states no license (inference, not a stated license)"
    gdat = lambda frame, crs, src: {  # noqa: E731
        "horizontal_frame": frame, "horizontal_crs": crs, "coordinate_epoch": "n/a (model grid)",
        "vertical_datum": "ellipsoidal", "geoid_model": "none", "pixel_registration": "point",
        "sources": {"horizontal_frame": src, "horizontal_crs": src, "vertical_datum": src,
                    "geoid_model": "the grid is itself the geoid model", "pixel_registration": src}}
    eg = RAW / "egm2008"
    out.append(feature("egm2008-2_5", [-180.0, -90.0, 180.0, 90.0], {
        "title": "EGM2008 geoid undulation, 2.5' grid (GeographicLib egm2008-2_5.pgm); same grid as planet-shape geoid_n",
        "stw:product": "geoid", "stw:hydro_flattened": None,
        "stw:collected": ["2008-01-01", "2008-12-31"], "stw:published": "2009-08-31",
        "stw:license_class": "pd", "stw:license": "NGA EGM2008: " + pd_reason + ". GeographicLib's .pgm is a mechanical resampling (no license stated for data files on https://geographiclib.sourceforge.io/C++/doc/geoid.html).",
        "stw:license_source": "https://earth-info.nga.mil/index.php?dir=wgs84&action=wgs84",
        "stw:attribution": "NGA Earth Gravitational Model 2008; grid packaged by C. F. F. Karney (GeographicLib)",
        "stw:datum": gdat("WGS84", "EPSG:4326", "https://geographiclib.sourceforge.io/C++/doc/geoid.html (rows from 90 N, columns from 0 E, posts at grid nodes, N above WGS84)"),
    }, {"archive": asset(eg / "egm2008-2_5.tar.bz2", "https://sourceforge.net/projects/geographiclib/files/geoids-distrib/egm2008-2_5.tar.bz2/download", ("source",)),
        "grid": asset(eg / "geoids/egm2008-2_5.pgm", "geoids/egm2008-2_5.pgm inside the archive")}))
    proj = STW / "proj"
    for gid, fname, title, ngs in (
            ("geoid12b-conus", "us_noaa_g2012bu0.tif", "NGS GEOID12B CONUS (PROJ GeoTIFF); also used for GEOID12A, whose CONUS grid is byte-identical", "g2012bu0.bin"),
            ("geoid18-conus", "us_noaa_g2018u0.tif", "NGS GEOID18 CONUS (PROJ GeoTIFF)", None)):
        a = {"grid": asset(proj / fname, f"https://cdn.proj.org/{fname}")}
        if ngs:
            for b in ("g2012au0.bin", "g2012bu0.bin"):
                d = "GEOID12A" if "2012a" in b else "GEOID12B"
                a[b] = asset(RAW / "ngs_geoid" / b, f"https://geodesy.noaa.gov/PC_PROD/{d}/Format_unix/{b}", ("source",))
        out.append(feature(gid, [-130.0, 24.0, -60.0, 58.0], {
            "title": title, "stw:product": "geoid", "stw:hydro_flattened": None,
            "stw:collected": ["2012-01-01", "2012-12-31"] if "12" in gid else ["2018-01-01", "2018-12-31"],
            "stw:published": "2013" if "12" in gid else "2019",
            "stw:license_class": "pd", "stw:license": "NOAA NGS: " + pd_reason,
            "stw:license_source": "https://geodesy.noaa.gov/GEOID/",
            "stw:attribution": "NOAA National Geodetic Survey hybrid geoid model",
            "stw:datum": gdat("NAD83(2011)", "EPSG:6318", "https://geodesy.noaa.gov/GEOID/ (NAD83(2011) to NAVD88 hybrid geoid)"),
        }, a))
    egp = proj / "us_nga_egm08_25.tif"
    out.append(feature("egm2008-proj-25", [-180.0, -90.0, 180.0, 90.0], {
        "title": "EGM2008 2.5' grid as PROJ GeoTIFF (used by spike S4 only)", "stw:product": "geoid", "stw:hydro_flattened": None,
        "stw:collected": ["2008-01-01", "2008-12-31"], "stw:published": "2019",
        "stw:license_class": "pd", "stw:license": "NGA EGM2008: " + pd_reason, "stw:license_source": "https://cdn.proj.org/files.geojson (license field empty; source NGA)",
        "stw:attribution": "NGA Earth Gravitational Model 2008",
        "stw:datum": gdat("WGS84", "EPSG:4326", "https://cdn.proj.org/files.geojson: WGS 84 (EPSG:4979) to EGM2008 height (EPSG:3855)"),
    }, {"grid": asset(egp, "https://cdn.proj.org/us_nga_egm08_25.tif")}))
    return out


def main():
    ITEMS.mkdir(parents=True, exist_ok=True)
    for d in items():
        (ITEMS / f"{d['id']}.json").write_text(json.dumps(d, indent=1) + "\n")
        print("wrote", d["id"])


if __name__ == "__main__":
    main()
