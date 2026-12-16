"""Python port of the `planet-shape` and `procgen-core` functions the pipeline needs.

Mirrors layers/planet-shape/src/cube.rs (S2 faces, quadratic st-to-uv, cube direction read as
the geodetic normal) and geoid.rs (EGM2008 2.5' grid, Catmull-Rom bicubic). Vectorized over
numpy arrays. Tested against s2sphere (topology) and the Rust test vectors in
pipeline/tests/test_geo.py.

Only arithmetic and sqrt are used on the path from a cell key to its normal, sin(latitude) and
cell area, so values are bit-identical however the keys are batched (IEEE correctly rounded
operations). Latitude and longitude in degrees need atan2; they are only used to index source
rasters.
"""
import numpy as np

WGS84_A = 6378137.0
WGS84_F = 1.0 / 298.257223563
WGS84_E2 = WGS84_F * (2.0 - WGS84_F)


def st_to_uv(s):
    """S2 quadratic projection, s in [0, 1] (extrapolates smoothly outside)."""
    s = np.asarray(s, dtype=np.float64)
    hi = (1.0 / 3.0) * (4.0 * s * s - 1.0)
    lo = (1.0 / 3.0) * (1.0 - 4.0 * (1.0 - s) * (1.0 - s))
    return np.where(s >= 0.5, hi, lo)


def uv_to_st(u):
    u = np.asarray(u, dtype=np.float64)
    with np.errstate(invalid="ignore"):
        hi = 0.5 * np.sqrt(1.0 + 3.0 * u)
        lo = 1.0 - 0.5 * np.sqrt(1.0 - 3.0 * u)
    return np.where(u >= 0.0, hi, lo)


def dst_du(s):
    """du/ds of the quadratic projection."""
    s = np.asarray(s, dtype=np.float64)
    return np.where(s >= 0.5, 8.0 * s / 3.0, 8.0 * (1.0 - s) / 3.0)


def uv_to_normal(face, u, v):
    """Unit direction (= geodetic normal) of face-local (u, v); same operation order as the
    Rust `uv_to_normal`. `face` may be a scalar or an array."""
    u = np.asarray(u, dtype=np.float64)
    v = np.asarray(v, dtype=np.float64)
    inv = 1.0 / np.sqrt(1.0 + (u * u + v * v))
    a, b, c = inv, u * inv, v * inv
    face = np.broadcast_to(np.asarray(face), a.shape)
    x = np.select([face == 0, face == 1, face == 2, face == 3, face == 4, face == 5],
                  [a, -b, -b, -a, c, c])
    y = np.select([face == 0, face == 1, face == 2, face == 3, face == 4, face == 5],
                  [b, a, -c, -c, -a, b])
    z = np.select([face == 0, face == 1, face == 2, face == 3, face == 4, face == 5],
                  [c, c, a, -b, -b, -a])
    return x, y, z


def face_of(x, y, z):
    """S2 GetFace (ties go to the higher axis)."""
    ax, ay, az = np.abs(x), np.abs(y), np.abs(z)
    axis = np.where(ax > ay, np.where(ax > az, 0, 2), np.where(ay > az, 1, 2))
    comp = np.choose(axis, [x, y, z])
    return np.where(comp < 0, axis + 3, axis).astype(np.int64)


def face_xyz_to_uv(face, x, y, z):
    face = np.broadcast_to(np.asarray(face), np.shape(x))
    with np.errstate(divide="ignore", invalid="ignore"):
        u = np.select([face == 0, face == 1, face == 2, face == 3, face == 4, face == 5],
                      [y / x, -x / y, -x / z, z / x, z / y, -y / z])
        v = np.select([face == 0, face == 1, face == 2, face == 3, face == 4, face == 5],
                      [z / x, z / y, -y / z, y / x, -x / y, -x / z])
    return u, v


def latlon_to_normal(lat_deg, lon_deg):
    la, lo = np.radians(lat_deg), np.radians(lon_deg)
    return np.cos(la) * np.cos(lo), np.cos(la) * np.sin(lo), np.sin(la)


def normal_to_latlon(x, y, z):
    """Geodetic latitude and longitude (degrees) of a unit geodetic normal."""
    return np.degrees(np.arctan2(z, np.hypot(x, y))), np.degrees(np.arctan2(y, x))


def normal_to_cell(x, y, z, level):
    """(face, i, j, frac_i, frac_j) of the level-`level` cell containing each direction
    (matches the Rust `normal_to_key`)."""
    face = face_of(x, y, z)
    u, v = face_xyz_to_uv(face, x, y, z)
    n = float(1 << level)
    s, t = uv_to_st(u) * n, uv_to_st(v) * n
    mx = (1 << level) - 1
    i = np.clip(np.floor(s), 0, mx).astype(np.int64)
    j = np.clip(np.floor(t), 0, mx).astype(np.int64)
    return face, i, j, s - i, t - j


def latlon_to_cell(lat_deg, lon_deg, level):
    return normal_to_cell(*latlon_to_normal(lat_deg, lon_deg), level)


def cell_point_normal(face, level, i, j, di=0.5, dj=0.5):
    """Unit normal at fractional position (i + di, j + dj) of level-`level` cells on `face`."""
    sc = 1.0 / float(1 << level)
    s = (np.asarray(i, dtype=np.float64) + di) * sc
    t = (np.asarray(j, dtype=np.float64) + dj) * sc
    return uv_to_normal(face, st_to_uv(s), st_to_uv(t))


def mn_radii_product(sinlat):
    """M * N (meridional times prime-vertical radius of curvature) on WGS84, m^2. The
    Gaussian curvature is 1 / (M N), so area on the ellipsoid = M N x solid angle of normals."""
    w2 = 1.0 - WGS84_E2 * sinlat * sinlat
    return WGS84_A * WGS84_A * (1.0 - WGS84_E2) / (w2 * w2)


def cell_area(face, level, i, j):
    """Ellipsoid surface area (m^2, height 0) of cells, by the midpoint rule on the solid
    angle Jacobian of the S2 quadratic projection times M N at the cell centre. Relative error
    against the exact area is O(cell size^2): 3e-6 at level 9 cells, 1e-10 at level 17 (tests)."""
    sc = 1.0 / float(1 << level)
    s = (np.asarray(i, dtype=np.float64) + 0.5) * sc
    t = (np.asarray(j, dtype=np.float64) + 0.5) * sc
    u, v = st_to_uv(s), st_to_uv(t)
    r2 = 1.0 + (u * u + v * v)
    domega = dst_du(s) * dst_du(t) * sc * sc / (r2 * np.sqrt(r2))
    _, _, z = uv_to_normal(face, u, v)
    return mn_radii_product(z) * domega


def canonical_cell(face, level, i, j):
    """Map possibly out-of-face cell indices (i or j in [-2, 2^level + 1], e.g. page border
    samples) to the canonical (face, i, j) of the cell that contains the extrapolated cell
    centre. Near a face edge the S2 net is continuous and cells line up 1:1 with the
    neighbour face, so the centre one or two cells beyond the edge lands in the right
    neighbour cell (the procgen-core `neighbor` result). Across a cube corner (both indices
    out of range) there is no true diagonal neighbour (ADR 0006 point 5); this returns the
    cell containing the extrapolated direction, which is deterministic."""
    face = np.asarray(face, dtype=np.int64)
    i = np.asarray(i, dtype=np.int64)
    j = np.asarray(j, dtype=np.int64)
    n = 1 << level
    out = (i < 0) | (i >= n) | (j < 0) | (j >= n)
    if not np.any(out):
        return np.broadcast_to(face, i.shape).copy(), i.copy(), j.copy()
    f2 = np.broadcast_to(face, i.shape).copy()
    i2, j2 = i.copy(), j.copy()
    fo = f2[out]
    x, y, z = cell_point_normal(fo, level, i[out], j[out])
    nf, ni, nj, _, _ = normal_to_cell(x, y, z, level)
    f2[out], i2[out], j2[out] = nf, ni, nj
    return f2, i2, j2


class Geoid:
    """EGM2008 undulation from GeographicLib's egm2008-2_5.pgm, Catmull-Rom bicubic exactly as
    planet-shape's `GeoidGrid::n_bicubic` (rows from 90 N southward, columns from 0 E,
    longitude wrap, reflection across the poles)."""

    def __init__(self, path):
        with open(path, "rb") as f:
            data = f.read()
        pos, offset, scale, dims = 0, None, None, None

        def line():
            nonlocal pos
            end = data.index(b"\n", pos)
            s = data[pos:end].decode("ascii", "replace")
            pos = end + 1
            return s

        if line() != "P5":
            raise ValueError(f"{path}: not a P5 PGM")
        while True:
            ln = line()
            if ln.startswith("#"):
                p = ln[1:].split()
                if len(p) >= 2 and p[0] == "Offset":
                    offset = float(p[1])
                elif len(p) >= 2 and p[0] == "Scale":
                    scale = float(p[1])
            else:
                dims = ln
                break
        w, h = (int(v) for v in dims.split())
        if line() != "65535":
            raise ValueError("expected maxval 65535")
        if offset is None or scale is None:
            raise ValueError("missing Offset/Scale in PGM header")
        self.width, self.height, self.offset, self.scale = w, h, offset, scale
        self.raw = np.frombuffer(data, dtype=">u2", count=w * h, offset=pos).reshape(h, w)

    def post(self, ix, iy):
        w, h = self.width, self.height
        ix = np.asarray(ix, dtype=np.int64)
        iy = np.asarray(iy, dtype=np.int64)
        flip = (iy < 0) | (iy >= h)
        iy2 = np.where(iy < 0, -iy, np.where(iy >= h, 2 * (h - 1) - iy, iy))
        ix2 = np.where(flip, ix + w // 2, ix) % w
        return self.offset + self.scale * self.raw[iy2, ix2].astype(np.float64)

    def n(self, lat_deg, lon_deg):
        lat = np.asarray(lat_deg, dtype=np.float64)
        lon = np.asarray(lon_deg, dtype=np.float64)
        res = self.width / 360.0
        fx = np.mod(lon, 360.0) * res
        fy = (90.0 - lat) * res
        ix = np.floor(fx)
        iy = np.minimum(np.floor(fy), self.height - 2.0)
        tx, ty = fx - ix, fy - iy
        ix, iy = ix.astype(np.int64), iy.astype(np.int64)
        wx, wy = _catmull_rom(tx), _catmull_rom(ty)
        out = np.zeros(np.broadcast(lat, lon).shape)
        for b in range(4):
            row = np.zeros_like(out)
            for a in range(4):
                row = row + wx[a] * self.post(ix - 1 + a, iy - 1 + b)
            out = out + wy[b] * row
        return out


def _catmull_rom(t):
    t2, t3 = t * t, t * t * t
    return (0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
            0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2))


_GEOID = None


def egm2008():
    global _GEOID
    if _GEOID is None:
        from .. import RAW
        p = RAW / "egm2008/geoids/egm2008-2_5.pgm"
        if not p.exists():
            raise FileNotFoundError(f"{p} missing: run layers/planet-shape/tools/fetch_egm2008.sh")
        _GEOID = Geoid(p)
    return _GEOID
