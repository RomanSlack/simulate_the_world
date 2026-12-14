"""Prepare a local flight pyramid. Read only intersecting COG windows, never whole datasets."""
import json
import math
import os
import struct
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import Window
from scipy import ndimage

from build_pages import STW, cell_latlon, latlon_to_cell, egm_sampler

CACHE = STW / "derived/flight"
TERRAIN = STW / "derived/terrain"
HEIGHT = Path(os.environ.get("STW_TERRAIN_PAGES", TERRAIN / "v4"))
if not (HEIGHT / "L11.pages").exists():
    HEIGHT = TERRAIN / "v4n"
RADIUS = 0.28  # degrees of latitude
VERSION = "v3"
SAMPLES = {"height": 3600, "color": 3000, "detail": 12000, "far": 600}


def report(message):
    print(f"flight: {message}", flush=True)


def source(kind, y, x):
    lat = f"{'N' if y >= 0 else 'S'}{abs(y):02}"
    lon = f"{'E' if x >= 0 else 'W'}{abs(x):03}"
    if kind in ("height", "far"):
        spacing = 30 if kind == "height" else 90
        name = f"Copernicus_DSM_COG_{spacing//3}_{lat}_00_{lon}_00_DEM"
        return f"https://copernicus-dem-{spacing}m.s3.amazonaws.com/{name}/{name}.tif"
    return (f"https://esa-worldcover-s2.s3.eu-central-1.amazonaws.com/rgbnir/2021/{lat}/"
            f"ESA_WorldCover_10m_2021_v200_{lat}{lon}_S2RGBNIR.tif")


def fetch(kind, y, x, bounds, cache):
    """The DSM uses point posts at the north and west edges. Sentinel uses pixel areas."""
    name = f"{kind}-{y}-{x}.npy"
    dest = cache / name
    if dest.exists():
        return np.load(dest)
    south, west, north, east = bounds
    url = source(kind, y, (x + 180) % 360 - 180)
    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_CONNECTTIMEOUT="5",
                      GDAL_HTTP_TIMEOUT="45", CPL_VSIL_CURL_ALLOWED_EXTENSIONS=".tif"):
        with rasterio.open(url) as ds:
            w, h = ds.width, ds.height
            left, right = round((west - x) * w), round((east - x) * w)
            top, bottom = round((y + 1 - north) * h), round((y + 1 - south) * h)
            win = Window(left, top, right - left, bottom - top)
            # Keep samples per degree constant across tiles of differing width.
            n = SAMPLES[kind]
            rows, cols = round((north - south) * n), round((east - west) * n)
            data = ds.read(out_shape=(ds.count, rows, cols), window=win)
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as f:
        np.save(f, data)
    os.replace(f.name, dest)
    return data


def extent(lat, radius):
    return radius, min(0.48, round(radius / math.cos(math.radians(lat)), 2))


def far_extent(lat):
    return 0.8, min(1.4, round(0.8 / math.cos(math.radians(lat)), 2))


def download(center, close, source_dir, folder):
    jobs, mosaics = {}, {}
    with ThreadPoolExecutor(4) as pool:
        for kind in ("height", "detail", "color", "far"):
            near = kind == "detail"
            lat, lon = close if near else center
            cache = folder if near else source_dir
            cache.mkdir(parents=True, exist_ok=True)
            dy, dx = extent(lat, 0.07 if near else RADIUS)
            if kind == "far":
                if abs(lat) > 89:
                    continue
                dy, dx = far_extent(lat)
            s, w, n, e = (round(v, 4) for v in (lat-dy, lon-dx, lat+dy, lon+dx))
            for y in range(math.floor(s), math.ceil(n)):
                for x in range(math.floor(w), math.ceil(e)):
                    bounds = max(s, y), max(w, x), min(n, y+1), min(e, x+1)
                    job = pool.submit(fetch, kind, y, x, bounds, cache)
                    jobs[job] = kind, dy, dx, n-bounds[2], bounds[1]-w
        for i, job in enumerate(as_completed(jobs)):
            kind, dy, dx, top, left = jobs[job]
            try:
                a = job.result()
            except rasterio.errors.RasterioError as exc:
                print(f"Missing {kind}: {exc}", file=sys.stderr)
                continue
            scale = SAMPLES[kind]
            if kind not in mosaics:
                mosaics[kind] = np.zeros((len(a), round(2*dy*scale), round(2*dx*scale)), a.dtype)
            target = mosaics[kind]
            row = round(top * scale)
            col = round(left * scale)
            target[:, row:row+a.shape[1], col:col+a.shape[2]] = a
            report(f"Satellite and elevation  {i+1}/{len(jobs)}")
    return mosaics


def coverage(lat, lon, dy, dx, level):
    """Project the footprint separately onto every cube face it touches."""
    y, x = np.mgrid[lat-dy:lat+dy:33j, lon-dx:lon+dx:33j]
    a, b = np.radians(y), np.radians(x)
    normal = np.array([np.cos(a)*np.cos(b), np.cos(a)*np.sin(b), np.sin(a)])
    faces = np.concatenate([normal, -normal]).argmax(axis=0)
    for face in np.unique(faces):
        with np.errstate(invalid="ignore", divide="ignore"):
            i, j = latlon_to_cell(face, level, y[faces == face], x[faces == face])
        m = (1 << (level-6)) - 1
        for pi in range(max(0, int(i.min()/64)), min(m, int(i.max()/64))+1):
            for pj in range(max(0, int(j.min()/64)), min(m, int(j.max()/64))+1):
                yield int(face), pi, pj


class Backdrop:
    """Read only the global pages needed at this patch's feathered edges."""
    def __init__(self, path, color):
        self.level = 10 if color else 11
        self.side = 1 << (self.level-6)
        count = 6*self.side**2
        self.keys = np.memmap(path, dtype="<u4", mode="r", offset=20, shape=(count, 3 if color else 7))
        self.lookup = np.empty((6, self.side, self.side), np.int32)
        self.lookup[tuple(self.keys[:, :3].T)] = np.arange(count)
        self.data = np.memmap(path, dtype="<u2", mode="r", offset=20+self.keys.nbytes,
                              shape=(count, 68, 68, 4 if color else 1))

    def sample(self, face, i, j):
        x, y = (np.clip(v/64, 0, self.side-1).astype(int) for v in (i, j))
        k = self.lookup[face, x, y]
        coords = (k, j-64*y+1.5, i-64*x+1.5)
        a = np.stack([ndimage.map_coordinates(b, coords, order=1, mode="nearest", output=np.float32)
                      for b in self.data.transpose(3, 0, 1, 2)])
        if len(a) == 4:
            return a / 65535
        return self.keys.view("<f4")[k, 3] + self.keys.view("<f4")[k, 4] * a


def pyramid(data, top=18):
    """Filter before decimating, including odd source dimensions."""
    result = {top: data}
    for level in range(top-1, 10, -1):
        _, h, w = data.shape
        data = np.pad(data, ((0, 0), (0, h%2), (0, w%2)), mode="edge")
        data = (data[:, ::2, ::2]+data[:, 1::2, ::2]+data[:, ::2, 1::2]+data[:, 1::2, 1::2]) * 0.25
        result[level] = data
    return result


def color_data(data):
    # WorldCover is surface reflectance. Preserve the linear response for relighting.
    raw = data.astype(np.float32) * 0.0001
    rgb = raw[:3]
    # Recover some local contrast lost to the two bilinear filters. Bound halos
    # around bright snow and water, and leave the mean alone.
    blur = ndimage.uniform_filter(rgb, size=(1, 3, 3))
    rgb += np.clip(0.55*(rgb-blur), -0.025, 0.025)
    raw[3] = data.any(axis=0)
    return raw


def sample(mips, base, center, span, level, face, pi, pj):
    lat, lon = center
    dy, dx = span
    i = pi[:, None, None]*64 + np.arange(-2, 66)
    j = pj[:, None, None]*64 + np.arange(-2, 66)[:, None]
    y, x = cell_latlon(face, level, *np.broadcast_arrays(i, j))
    v, u = lat-y, (x-lon+180)%360-180
    edge = np.maximum(abs(v)/dy, abs(u)/dx)
    data = mips[min(level, 18)]
    scale = 2**max(0, 18-level)
    color = len(data) == 4
    n = 3000 if color else 3600
    offset = -0.5 if color else 0.
    coords = [((t+d)*n+offset+0.5)/scale-0.5 for t, d in ((v, dy), (u, dx))]
    result = np.stack([ndimage.map_coordinates(b, coords, order=1, mode="nearest") for b in data])
    if level > 18:
        # Fade the full-resolution scene into its regional overview, including
        # across page borders. This also keeps no-data pixels out of the blend.
        lat0, lon0 = mips["close"]
        hy, hx = extent(lat0, 0.07)
        dv, du = lat0-y, (x-lon0+180)%360-180
        a = np.clip((1-np.maximum(abs(dv)/hy, abs(du)/hx))*4, 0, 1)
        coords = ((dv+hy)*12000/2**(20-level)-0.5, (du+hx)*12000/2**(20-level)-0.5)
        sharp = np.stack([ndimage.map_coordinates(b, coords, order=1, mode="nearest") for b in mips[level]])
        result += (sharp-result)*(a*sharp[3])
    if "far" in mips:
        # Use the 90 m DSM overview for ridgelines beyond the detailed patch.
        fy, fx = far_extent(lat)
        a = np.clip((edge-0.7)/0.27, 0, 1)
        far = mips["far"][min(16, level)]
        factor = 2**max(0, 16-level)
        coords = [((t+d)*600+0.5)/factor-0.5 for t, d in ((v, fy), (u, fx))]
        distant = ndimage.map_coordinates(far[0], coords, order=1, mode="nearest")
        result[0] += (distant-result[0])*(a*a*(3-2*a))
        edge = np.maximum(abs(v)/fy, abs(u)/fx)
    # WGS84 ellipsoidal metres, matching the global pages.
    if not color:
        result[0] += mips["geoid"](y, x)
    mask = edge > 0.68
    if color:
        mask |= result[3] <= 0
    shift = 2**(level-base.level)
    ii, jj = np.broadcast_arrays(i, j)
    bg = base.sample(face, (ii[mask]+0.5)/shift, (jj[mask]+0.5)/shift)
    t = np.clip((edge[mask]-0.68)/0.29, 0, 1)
    if color:
        t[result[3][mask] <= 0] = 1
    result[:, mask] += (bg-result[:, mask]) * (t*t*(3-2*t))
    return result


def write_pages(path, level, keys, mips, base, center, span):
    color = len(mips[18]) == 4
    directory = bytearray(b"STWAPG01" if color else b"STWTPG01")
    directory += struct.pack("<III", level, len(keys), 68)
    with path.open("wb") as out:
        out.seek(20+len(keys)*(12 if color else 28))
        for start in range(0, len(keys), 64):
            chunk = keys[start:start+64]
            faces, pi, pj = np.array(chunk).T
            for face in np.unique(faces):
                use = faces == face
                pages = sample(mips, base, center, span, level, face, pi[use], pj[use])
                if color:
                    directory += np.stack([faces[use], pi[use], pj[use]], axis=1).astype("<u4").tobytes()
                    out.write(np.rint(np.clip(pages.transpose(1, 2, 3, 0), 0, 1)*65535).astype("<u2").tobytes())
                else:
                    for x, y, a in zip(pi[use], pj[use], pages[0]):
                        lo = a.min()
                        scale = max(a.max()-lo, 1e-3)/65534
                        inside = a[2:-2, 2:-2]
                        directory += struct.pack("<IIIffff", face, x, y, lo, scale, inside.min(), inside.max())
                        out.write(np.rint((a-lo)/scale).astype("<u2").tobytes())
        out.seek(0)
        out.write(directory)


def build(folder, kind, data, center, close, extra):
    span = extent(center[0], RADIUS)
    color = kind == "color"
    folder.mkdir()
    prefix, root, initial = ("A", TERRAIN/"albedo/v5-june", 10) if color else ("L", HEIGHT, 11)
    base = Backdrop(root / f"{prefix}{initial}.pages", color)
    levels = [dict(l, file=os.path.relpath(root/l["file"], folder))
              for l in json.loads((root/"index.json").read_text())["levels"] if l["level"] <= initial]
    if color:
        data = color_data(data)
    else:
        data[0][data[0] == 0] = -8
    mips = pyramid(data)
    if not color:
        y, x = center
        if extra is not None:
            extra[extra == 0] = -8
            mips["far"] = pyramid(extra, 16)
        mips["geoid"] = egm_sampler(max(-90, y-1), min(90, y+1), x-1.6, x+1.6, 0.025)
    if color and extra is not None:
        mips["close"] = close
        mips[20] = color_data(extra)
        a = mips[20]
        mips[19] = (a[:, ::2, ::2]+a[:, 1::2, ::2]+a[:, ::2, 1::2]+a[:, 1::2, 1::2])*0.25
    for level in range(initial+1, 21 if 20 in mips else 19):
        if level == 19:
            report("Resolving streets and fields")
        footprint = (*close, *extent(close[0], 0.07)) if level > 18 else (*center, *span)
        if "far" in mips and level <= 16:
            footprint = (*center, *far_extent(center[0]))
        keys = list(coverage(*footprint, level))
        file = f"{prefix}{level}.pages"
        write_pages(folder/file, level, keys, mips, base, center, span)
        levels.append(dict(level=level, file=file, pages=len(keys)))
    (folder/"index.json").write_text(json.dumps(dict(levels=levels, side=68, border=2, page_cells=64)))


def prepare(lat, lon):
    if abs(lat) > 89.5:
        return None
    center = round(lat, 1), round(lon, 1)
    close = round(lat, 2), round(lon, 2)
    folder = CACHE / VERSION / f"{close[0]:.2f}_{close[1]:.2f}"
    source_dir = CACHE / "v1" / f"{center[0]:.2f}_{center[1]:.2f}" / "source"
    pack = folder / "pages"
    if pack.exists():
        report("Using cached terrain")
        return pack
    report("Locating satellite scenes")
    folder.mkdir(parents=True, exist_ok=True)
    mosaics = download(center, close, source_dir, CACHE/"v2"/folder.name)
    extra = {"color": mosaics.pop("detail", None), "height": mosaics.pop("far", None)}
    if not mosaics:
        return None
    with tempfile.TemporaryDirectory(dir=folder) as work:
        stage = Path(work)
        for kind, data in mosaics.items():
            report("Mapping surface color" if kind == "color" else "Building relief")
            build(stage/kind, kind, data, center, close, extra[kind])
        stage.rename(pack)
    return pack


def launch(lat, lon, command):
    start = time.monotonic()
    pack = None
    try:
        pack = prepare(lat, lon)
    except (OSError, ValueError, rasterio.errors.RasterioError) as exc:
        print(f"Local detail unavailable: {exc}", file=sys.stderr)
    layers = []
    for kind, key in (("height", "STW_TERRAIN_PAGES"), ("color", "STW_ALBEDO_DIR")):
        if pack and (pack/kind/"index.json").exists():
            os.environ[key] = str(pack/kind)
            layers.append(kind)
    if "height" not in layers:
        # --eye is relative to the sea floor on global pages.
        base = Backdrop(HEIGHT/"L11.pages", False)
        face = next(coverage(lat, lon, 0, 0, 11))[0]
        with np.errstate(invalid="ignore", divide="ignore"):
            i, j = latlon_to_cell(face, 11, lat, lon)
        ground = base.sample(face, np.array([i]), np.array([j]))[0, 0]
        os.environ["STW_FLIGHT_EYE"] = str(2250 - min(ground, 0))
    if len(layers) == 2:
        notice = "Local terrain and satellite color. Detail fades into the global map."
    elif layers:
        notice = f"Local {layers[0]} only. Using global coverage for the other layer."
    else:
        notice = "Local data unavailable. Flying over the global map."
    print("coverage: " + notice, flush=True)
    print(f"Flight preparation {time.monotonic()-start:.2f}s, {pack}", flush=True)
    if command:
        os.execvp(command[0], command)


if __name__ == "__main__":
    launch(*map(float, sys.argv[1:3]), sys.argv[3:])
