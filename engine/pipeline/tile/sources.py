"""Sources that the tiler samples: give world-frame ellipsoidal heights at world (lat, lon).

Each source is built from a catalog item and its datum record through pipeline.normalize, so
the tiler never reads a file header for datum information.

CopernicusTiles: 1 x 1 degree Copernicus DEM tiles (GLO-30 or GLO-90), pixel-is-point posts at
whole multiples of the post spacing (verified: GDAL reports the origin half a post west and
north of the tile corner, i.e. it already converted Point to Area), longitude spacing widening
by latitude band. Interpolation is linear in longitude along each post row (each row uses its
own tile's column spacing, so band boundaries are handled), then linear in latitude between
rows. Tiles absent from the bucket are no data.
"""
import re
from collections import OrderedDict

import numpy as np
import rasterio

from ..normalize import from_world, vertical_to_world

TILE_RE = re.compile(r"Copernicus_DSM_COG_(\d+)_([NS])(\d\d)_00_([EW])(\d\d\d)_00_DEM\.tif$")


def first_post(ds, datum):
    """(x, y) of post (row 0, col 0) from the datum record's registration, using the file
    header only to know what GDAL already did: for AREA_OR_POINT=Point GDAL moves the reported
    origin half a post up-left, so its pixel-centre convention lands on the posts."""
    tr = ds.transform
    tag = (ds.tags().get("AREA_OR_POINT") or "Area").lower()
    reg = datum["pixel_registration"]
    # (record, header) -> offset of the first post from GDAL's reported origin, in posts
    k = {("point", "point"): 0.5,   # GDAL shifted the origin; centres are on the posts
         ("area", "area"): 0.5,     # plain pixel-is-area
         ("point", "area"): 0.0,    # header wrong: its origin is the first post itself
         ("area", "point"): 1.0}[(reg, tag)]  # header wrong: undo GDAL's shift, then centre
    return tr.c + k * tr.a, tr.f + k * tr.e


def tile_name(res_code, lat0, lon0):
    ns = "N" if lat0 >= 0 else "S"
    ew = "E" if lon0 >= 0 else "W"
    return f"Copernicus_DSM_COG_{res_code}_{ns}{abs(lat0):02d}_00_{ew}{abs(lon0):03d}_00_DEM.tif"


class CopernicusTiles:
    def __init__(self, paths, datum, res_code="30", cache_tiles=48):
        """paths: {(lat0, lon0): path} of available tiles (south-west corner integer degrees).
        datum: the catalog datum record (must say EGM2008 heights, pixel-is-point)."""
        self.paths = dict(paths)
        self.datum = datum
        self.res_code = res_code
        self.rows_per_deg = 1200 if res_code == "30" else 3600
        self.cache = OrderedDict()
        self.cache_tiles = cache_tiles
        if datum.get("pixel_registration") != "point":
            raise ValueError("Copernicus datum record must state pixel-is-point")

    def _tile(self, key):
        t = self.cache.get(key)
        if t is not None:
            self.cache.move_to_end(key)
            return t
        p = self.paths.get(key)
        if p is None:
            t = None
        else:
            with rasterio.open(p) as d:
                a = d.read(1).astype(np.float32)
                lon0, lat0 = first_post(d, self.datum)
                if abs(lon0 - key[1]) > 1e-9 or abs(lat0 - (key[0] + 1)) > 1e-9:
                    raise ValueError(f"{p}: first post at ({lat0}, {lon0}), expected tile corner")
                if d.height != self.rows_per_deg:
                    raise ValueError(f"{p}: {d.height} rows, expected {self.rows_per_deg}")
            t = (a, d.width)
        self.cache[key] = t
        if len(self.cache) > self.cache_tiles:
            self.cache.popitem(last=False)
        return t

    def _row_values(self, R, lon):
        """Values on global post row R (integer array, R = 0 at 90 N, spacing 1/rows_per_deg
        degrees) at longitudes lon, linear along the row. NaN where no data."""
        rpd = self.rows_per_deg
        # the tile holding row R: rows at lat in (lat0, lat0 + 1], its first row (r = 0) is at
        # lat0 + 1; integer arithmetic so rows on whole degrees cannot be misassigned
        lat0 = 89 - R // rpd
        r = R % rpd
        lonw = np.mod(lon + 180.0, 360.0) - 180.0
        lon0 = np.floor(lonw).astype(np.int64)
        out = np.full(R.shape, np.nan)
        code = (lat0 + 100) * 1000 + (lon0 + 200)   # 1-D key: np.unique(axis=0) is 30x slower
        for cv in (np.unique(code) if R.size else []):
            la, lo = int(cv) // 1000 - 100, int(cv) % 1000 - 200
            m = code == cv
            t = self._tile((int(la), int(lo)))
            if t is None:
                continue
            a, w = t
            cpd = w  # columns per degree in this tile
            fc = (lonw[m] - lo) * cpd
            c0 = np.floor(fc).astype(np.int64)
            fx = fc - c0
            rr = r[m]
            v0 = a[rr, np.minimum(c0, w - 1)].astype(np.float64)
            # c0 + 1 == w is the first column of the eastern neighbour tile, same row
            v1 = np.empty_like(v0)
            inside = c0 + 1 < w
            v1[inside] = a[rr[inside], c0[inside] + 1]
            if (~inside).any():
                east = self._tile((int(la), int(((lo + 1 + 180) % 360) - 180)))
                if east is None:
                    v1[~inside] = np.nan
                else:
                    v1[~inside] = east[0][rr[~inside], 0]
            out[m] = v0 * (1.0 - fx) + v1 * fx
        return out

    def orthometric(self, lat, lon):
        shape = np.shape(lat)
        lat = np.ravel(lat)
        lon = np.ravel(lon)
        rpd = self.rows_per_deg
        fR = (90.0 - lat) * rpd
        R0 = np.floor(fR).astype(np.int64)
        ty = fR - R0
        a = self._row_values(R0, lon)
        b = self._row_values(R0 + 1, lon)
        return (a * (1.0 - ty) + b * ty).reshape(shape)

    def vertical(self, lat, lon):
        return vertical_to_world(self.datum, lat, lon)

    def heights(self, lat, lon):
        """World-frame ellipsoidal height (m) at world (lat, lon) degrees. The horizontal frame
        difference WGS84(G1150) epoch ~2013 vs ITRF2020 epoch 2020.0 (decimetres) is not applied:
        see the datum record's `horizontal_residual_m`."""
        H = self.orthometric(lat, lon)
        return H + vertical_to_world(self.datum, lat, lon)


class ProjectedRaster:
    """A raster in a projected (or geographic) source crs, e.g. 3DEP 1 m UTM tiles. Bilinear
    between posts; NaN where any of the four posts is no data or outside the raster."""

    def __init__(self, path, datum):
        self.path, self.datum = path, datum
        with rasterio.open(path) as d:
            self.a = d.read(1).astype(np.float64)
            nod = d.nodata
            self.x0, self.y0 = first_post(d, datum)
            self.dx, self.dy = d.transform.a, d.transform.e
        if nod is not None:
            self.a[self.a == nod] = np.nan
        self.a[self.a < -1e5] = np.nan

    def source_values(self, x, y):
        fc = (x - self.x0) / self.dx
        fr = (y - self.y0) / self.dy
        c0 = np.floor(fc).astype(np.int64)
        r0 = np.floor(fr).astype(np.int64)
        tx, ty = fc - c0, fr - r0
        h, w = self.a.shape
        ok = (c0 >= 0) & (r0 >= 0) & (c0 + 1 < w) & (r0 + 1 < h)
        out = np.full(np.shape(x), np.nan)
        c, r, tx, ty = c0[ok], r0[ok], tx[ok], ty[ok]
        a = self.a
        out[ok] = ((a[r, c] * (1 - tx) + a[r, c + 1] * tx) * (1 - ty)
                   + (a[r + 1, c] * (1 - tx) + a[r + 1, c + 1] * tx) * ty)
        return out

    def heights(self, lat, lon):
        x, y, dz = from_world(self.datum, lat, lon)
        return self.source_values(x, y) + dz


class Priority:
    """First source with data wins per point (no bias removal or feathering: that is the Fuse
    stage, data-pipeline-0006)."""

    def __init__(self, sources):
        self.sources = sources

    def heights_src(self, lat, lon):
        out = np.full(np.shape(lat), np.nan)
        idx = np.full(np.shape(lat), -1, dtype=np.int64)
        for k, s in enumerate(self.sources):
            need = np.isnan(out)
            if not need.any():
                break
            v = s.heights(lat[need], lon[need])
            out[need] = v
            idx[need] = np.where(np.isnan(v), -1, k)
        return out, idx


class Shifted:
    """A source corrected by the Fuse stage: heights(x) = source.heights(x + u) + bias, u = (east,
    north) metres in the local tangent plane (pipeline/fuse/copernicus.py estimates u and bias)."""

    def __init__(self, source, shift_e_m, shift_n_m, bias_m):
        self.source, self.ue, self.un, self.bias = source, shift_e_m, shift_n_m, bias_m

    def heights(self, lat, lon):
        lat = np.asarray(lat, dtype=np.float64)
        lon = np.asarray(lon, dtype=np.float64)
        p = np.radians(lat)
        e2 = 0.00669437999014
        w = np.sqrt(1.0 - e2 * np.sin(p) ** 2)
        m = 6378137.0 * (1.0 - e2) / w ** 3           # meridian radius of curvature
        n = 6378137.0 / w                              # prime vertical
        return self.source.heights(lat + np.degrees(self.un / m),
                                   lon + np.degrees(self.ue / (n * np.cos(p)))) + self.bias


class IndexedRaster(ProjectedRaster):
    """A ProjectedRaster plus a u8 raster on the same grid saying which input dominates each
    post (e.g. the Fuse stage's source.tif); index_map maps its values to manifest source
    indices (255 = none). heights_src gives the tiler the page source_mask bits."""

    def __init__(self, path, datum, index_path, index_map):
        super().__init__(path, datum)
        with rasterio.open(index_path) as d:
            self.idx = d.read(1)
        lut = np.full(256, -1, dtype=np.int64)
        for k, v in index_map.items():
            lut[int(k)] = v
        self.lut = lut

    def heights_src(self, lat, lon):
        x, y, dz = from_world(self.datum, lat, lon)
        h = self.source_values(x, y) + dz
        c = np.floor((x - self.x0) / self.dx + 0.5).astype(np.int64)
        r = np.floor((y - self.y0) / self.dy + 0.5).astype(np.int64)
        hh, ww = self.idx.shape
        ok = (c >= 0) & (r >= 0) & (c < ww) & (r < hh) & ~np.isnan(h)
        out = np.full(np.shape(h), -1, dtype=np.int64)
        out[ok] = self.lut[self.idx[r[ok], c[ok]]]
        return h, out
