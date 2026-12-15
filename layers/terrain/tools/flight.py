"""Prepare a local flight pyramid. Read only intersecting COG windows, never whole datasets."""
import json
import math
import os
import struct
import shutil
from itertools import groupby
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import numpy as np
import rasterio
from rasterio.windows import Window, from_bounds
from scipy import ndimage

from build_pages import STW, cell_latlon, latlon_to_cell, egm_sampler

CACHE = STW / "derived/flight"
TERRAIN = STW / "derived/terrain"
HEIGHT = Path(os.environ.get("STW_TERRAIN_PAGES", TERRAIN / "v4"))
if not (HEIGHT / "L11.pages").exists():
    HEIGHT = TERRAIN / "v4n"
RADIUS = 0.28  # degrees of latitude
VERSION = "v10"
SAMPLES = {"height": 3600, "color": 3000, "detail": 12000, "far": 1200, "relief": 10800}


def report(message):
    print(f"flight: {message}", flush=True)


def source(kind, y, x):
    lat = f"{'N' if y >= 0 else 'S'}{abs(y):02}"
    lon = f"{'E' if x >= 0 else 'W'}{abs(x):03}"
    if kind == "relief":
        tile = f"n{y+1:02}w{abs(x):03}"
        return ("https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/"
                f"{tile}/USGS_13_{tile}.tif")
    if kind in ("height", "far"):
        spacing = 30 if kind == "height" else 90
        name = f"Copernicus_DSM_COG_{spacing//3}_{lat}_00_{lon}_00_DEM"
        return f"https://copernicus-dem-{spacing}m.s3.amazonaws.com/{name}/{name}.tif"
    return (f"https://esa-worldcover-s2.s3.eu-central-1.amazonaws.com/rgbnir/2021/{lat}/"
            f"ESA_WorldCover_10m_2021_v200_{lat}{lon}_S2RGBNIR.tif")


def open_tile(kind, y, x):
    x = (x + 180) % 360 - 180
    try:
        return rasterio.open(source(kind, y, x))
    except rasterio.errors.RasterioIOError as exc:
        # Some countries are absent from the public 30 m product.
        if kind != "height" or "404" not in str(exc):
            raise
        return rasterio.open(source("far", y, x))


def fetch(kind, y, x, bounds, cache):
    """The DSM uses point posts at the north and west edges. Sentinel uses pixel areas."""
    name = f"{kind}-{y}-{x}.npy" if kind != "far" else f"far90-{y}-{x}.npy"
    dest = cache / name
    if dest.exists():
        return np.load(dest)
    south, west, north, east = bounds
    with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_CONNECTTIMEOUT="5",
                      GDAL_HTTP_TIMEOUT="45", CPL_VSIL_CURL_ALLOWED_EXTENSIONS=".tif"):
        with open_tile(kind, y, x) as ds:
            w, h = ds.width, ds.height
            left, right = round((west - x) * w), round((east - x) * w)
            top, bottom = round((y + 1 - north) * h), round((y + 1 - south) * h)
            win = Window(left, top, right - left, bottom - top)
            if kind == "relief":
                # 3DEP tiles overlap. Locate posts by the GeoTIFF transform.
                win = from_bounds(west, south, east, north, ds.transform)
            # Keep samples per degree constant across tiles of differing width.
            n = SAMPLES[kind]
            rows, cols = round((north - south) * n), round((east - west) * n)
            data = ds.read(out_shape=(ds.count, rows, cols), window=win)
            if kind == "relief":
                data[~np.isfinite(data) | (data < -500)] = np.nan
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as f:
        np.save(f, data)
    os.replace(f.name, dest)
    return data


def extent(lat, radius):
    return radius, min(0.48, round(radius / math.cos(math.radians(lat)), 2))


def far_extent(lat):
    return 0.8, min(1.4, round(0.8 / math.cos(math.radians(lat)), 2))


def aerial_detail(close):
    try:
        from aerial import ortho
        return ortho(CACHE/"ortho", *close)
    except (OSError, ValueError, ImportError) as exc:
        print(f"Aerial imagery unavailable: {exc}", file=sys.stderr)
        return None


def download(center, close, source_dir, folder):
    from alpine import snow_bands, restore_snow
    folder.mkdir(parents=True, exist_ok=True)
    jobs, mosaics = {}, {}
    with ThreadPoolExecutor(4) as pool:
        image = pool.submit(aerial_detail, close)
        snow = pool.submit(snow_bands, folder, close, extent(close[0], .07))
        for kind in ("height", "detail", "color", "far", "relief"):
            near = kind in ("detail", "relief")
            lat, lon = close if near else center
            if kind == "relief":
                if not (24.4 < lat < 49 and -125 < lon < -66.9):
                    continue
                if not (STW / "proj/us_noaa_g2018u0.tif").is_file():
                    continue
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
                # Polar and ocean tiles can be absent. Treat a failed transfer
                # differently so a timeout never bakes a false coastline.
                if kind != "relief" and "404" not in str(exc):
                    raise
                print(f"Missing {kind}: {exc}", file=sys.stderr)
                continue
            scale = SAMPLES[kind]
            if kind not in mosaics:
                mosaics[kind] = np.full((len(a), round(2*dy*scale), round(2*dx*scale)),
                                        np.nan if kind == "relief" else 0, a.dtype)
            target = mosaics[kind]
            row = round(top * scale)
            col = round(left * scale)
            target[:, row:row+a.shape[1], col:col+a.shape[2]] = a
            report(f"Satellite and elevation  {i+1}/{len(jobs)}")
        mosaics["aerial"] = image.result()
        try:
            bands = snow.result()
            if bands and "detail" in mosaics:
                restore_snow(mosaics["detail"], *bands)
        except rasterio.errors.RasterioError as exc:
            print(f"Snow detail unavailable: {exc}", file=sys.stderr)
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
        for pi in range(min(m, max(0, int(i.min()/64))), min(m, int(i.max()/64))+1):
            for pj in range(min(m, max(0, int(j.min()/64))), min(m, int(j.max()/64))+1):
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


def fill_alpine_gaps(data, dem, latitude=0):
    """Estimate missing mountain reflectance from local pixels at comparable elevations."""
    height = ndimage.zoom(dem[0], 5/6, order=1)
    missing = ~data.any(0)
    fill = missing & (height > 0)
    if not fill.any():
        return
    # Exclude empty ocean pixels. Use the mean in 200 m bands, interpolating
    # empty bands between the closest available elevations in this scene.
    valid = ~missing & (height > 0)
    if not valid.any():
        return
    bands = (height[valid]/200).astype(int)
    count = np.bincount(bands)
    bins = np.flatnonzero(count)
    # Missing snow pixels on cliffs used to turn the whole face into ice.
    # Use the incline and the local ridge shape to expose steep rock.
    dy, dx = np.gradient(height, 37.1, 37.1*math.cos(math.radians(latitude)))
    slope = np.hypot(dx[fill], dy[fill])
    ridge = (height - ndimage.uniform_filter(height, size=9))[fill]
    bare = np.clip((slope-.63)*1.25 + np.clip(ridge/110, -.2, .35), 0, 1)
    bare[ndimage.minimum_filter(height, size=3)[fill] <= 0] = 0
    for channel in data[:3]:
        sums = np.bincount(bands, weights=channel[valid])
        estimate = np.interp(height[fill]/200-0.5, bins, sums[bins]/count[bins])
        channel[fill] = estimate - bare*np.maximum(estimate-1150, 0)


def color_data(data):
    # WorldCover is surface reflectance. Preserve the linear response for relighting.
    raw = data.astype(np.float32) * 0.0001
    # Restrict canopy colour recovery to leaves with a strong infrared return.
    red, green, blue, nir = raw
    ndvi = (nir-red) / np.maximum(nir+red, .001)
    canopy = np.clip((ndvi-.34)*3, 0, 1) * np.clip((nir-.09)*8, 0, 1)
    green += canopy * (.032*nir - .03*green)
    blue *= 1-.12*canopy
    red *= 1+.08*canopy
    # Bright snow in the composite already includes blue skylight. Reduce that
    # cast before the runtime lights the slopes a second time.
    snow = np.clip((raw[0]-0.25)*3, 0, 1)
    raw[:3] += (raw[1:2]-raw[:3]) * (0.85*snow)
    raw[:3] /= 1+np.maximum(green-.45, 0)*.8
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
    if not color and level >= 18 and "cubic" in mips:
        result = ndimage.map_coordinates(mips["cubic"], coords, order=3, mode="nearest",
                                         prefilter=False)[None]
    else:
        result = np.stack([ndimage.map_coordinates(b, coords, order=1, mode="nearest") for b in data])
    if color and level > 18:
        # Fade the full-resolution scene into its regional overview, including
        # across page borders. This also keeps no-data pixels out of the blend.
        lat0, lon0 = mips["close"]
        hy, hx = extent(lat0, 0.07)
        dv, du = lat0-y, (x-lon0+180)%360-180
        a = np.clip((1-np.maximum(abs(dv)/hy, abs(du)/hx))*4, 0, 1)
        coords = ((dv+hy)*12000/2**max(0, 20-level)-0.5, (du+hx)*12000/2**max(0, 20-level)-0.5)
        sharp = np.stack([ndimage.map_coordinates(b, coords, order=1, mode="nearest") for b in mips[min(level, 20)]])
        result += (sharp-result)*(a*sharp[3])
    if level >= 20 and "aerial" in mips:
        result[:3] *= mips["aerial"](y, x, level)
    if "far" in mips:
        # Use the 90 m DSM for ridgelines beyond the detailed patch.
        fy, fx = far_extent(lat)
        a = np.clip((edge-0.7)/0.27, 0, 1)
        far = mips["far"][min(17, level)]
        factor = 2**max(0, 17-level)
        coords = [((t+d)*SAMPLES["far"]+0.5)/factor-0.5 for t, d in ((v, fy), (u, fx))]
        distant = ndimage.map_coordinates(far[0], coords, order=1, mode="nearest")
        result[0] += (distant-result[0])*(a*a*(3-2*a))
        edge = np.maximum(abs(v)/fy, abs(u)/fx)
    # WGS84 ellipsoidal metres, matching the global pages.
    if not color:
        result[0] += mips["geoid"](y, lon+u)
        if level >= 18 and "relief" in mips:
            lat0, lon0 = mips["close"]
            hy, hx = extent(lat0, 0.07)
            dv, du = lat0-y, x-lon0
            weight = np.clip((1-np.maximum(abs(dv)/hy, abs(du)/hx))*4, 0, 1)
            k = 10800 / 2**(20-level)
            ij = ((dv+hy)*k-.5, (du+hx)*k-.5)
            z = ndimage.map_coordinates(mips["relief"][level][0], ij, order=1, mode="nearest")
            z += mips["navd88"](y, x)
            result[0] += np.where(np.isfinite(z), (z-result[0])*weight, 0)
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
    def blocks():
        for face, group in groupby(keys, lambda key: key[0]):
            columns = np.array(list(group), dtype="<u4")
            for start in range(0, len(columns), 48):
                yield face, columns[start:start+48]

    def encode(block):
        face, addresses = block
        # Cast before subtracting the border on page zero.
        _, pi, pj = addresses.astype(int).T
        pages = sample(mips, base, center, span, level, face, pi, pj)
        if color:
            q = np.rint(np.clip(pages.transpose(1, 2, 3, 0), 0, 1)*65535)
            return addresses.tobytes(), q.astype("<u2").tobytes()
        entries, payload = bytearray(), bytearray()
        for x, y, a in zip(pi, pj, pages[0]):
            lo = a.min()
            scale = max(a.max()-lo, 1e-3)/65534
            inside = a[2:-2, 2:-2]
            entries += struct.pack("<IIIffff", face, x, y, lo, scale, inside.min(), inside.max())
            payload += np.rint((a-lo)/scale).astype("<u2").tobytes()
        return entries, payload

    with path.open("wb") as out, ThreadPoolExecutor(4) as pool:
        out.seek(20+len(keys)*(12 if color else 28))
        for entries, payload in pool.map(encode, blocks()):
            directory += entries
            out.write(payload)
        out.seek(0)
        out.write(directory)


def build(folder, kind, data, center, close, extra, image):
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
        mips["cubic"] = ndimage.spline_filter(data[0], order=3, mode="nearest", output=np.float32)
        if image is not None:
            mips["close"] = close
            mips["relief"] = pyramid(image, 20)
            mips["navd88"] = egm_sampler(close[0]-.2, close[0]+.2, close[1]-.3, close[1]+.3,
                                          .025, "us_noaa_g2018u0.tif")
        if extra is not None:
            extra[extra == 0] = -8
            mips["far"] = pyramid(extra, 17)
        mips["geoid"] = egm_sampler(max(-90, y-1), min(90, y+1), x-1.6, x+1.6, 0.025)
    if color and extra is not None:
        mips["close"] = close
        mips[20] = color_data(extra)
        a = mips[20]
        mips[19] = (a[:, ::2, ::2]+a[:, 1::2, ::2]+a[:, ::2, 1::2]+a[:, 1::2, 1::2])*0.25
    last = 20 if 20 in mips else 18
    if not color:
        last = 20 if "relief" in mips else 19
    if color and image and 20 in mips:
        credit, air_span, mips["aerial"] = image
        (folder/"credit.txt").write_text(credit)
        last = 22
    for level in range(initial+1, last+1):
        if level == 19:
            report("Resolving forests and snow" if color else "Tracing ridgelines")
        footprint = (*close, *extent(close[0], 0.07)) if level > 18 else (*center, *span)
        if color and level > 20:
            footprint = air_span
        if "far" in mips and level <= 17:
            footprint = (*center, *far_extent(center[0]))
        keys = list(coverage(*footprint, level))
        file = f"{prefix}{level}.pages"
        write_pages(folder/file, level, keys, mips, base, center, span)
        levels.append(dict(level=level, file=file, pages=len(keys)))
    index = dict(levels=levels, side=68, border=2, page_cells=64)
    if color:
        index.update(season="annual 2021, June backdrop", centre_doy=183)
    (folder/"index.json").write_text(json.dumps(index))


def prepare(lat, lon):
    if abs(lat) > 89.5:
        return None
    center = round(lat, 1), round(lon, 1)
    close = round(lat, 2), round(lon, 2)
    folder = CACHE / VERSION / f"{close[0]:.2f}_{close[1]:.2f}"
    source_dir = CACHE / "windows" / f"{center[0]:.2f}_{center[1]:.2f}"
    pack = folder / "pages"
    if pack.exists():
        report("Using cached terrain")
        return pack
    report("Locating satellite scenes")
    folder.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(folder).free < 700_000_000:
        raise OSError("Low disk space for flight pages")
    mosaics = download(center, close, source_dir, CACHE/"windows"/folder.name)
    fine = {"color": mosaics.pop("aerial", None), "height": mosaics.pop("relief", None)}
    extra = {"color": mosaics.pop("detail", None), "height": mosaics.pop("far", None)}
    if not mosaics:
        return None
    with tempfile.TemporaryDirectory(dir=folder) as work:
        stage = Path(work)
        if "height" in mosaics and "color" in mosaics:
            fill_alpine_gaps(mosaics["color"], mosaics["height"], center[0])
        for kind, data in sorted(mosaics.items(), reverse=True):
            report("Mapping surface color" if kind == "color" else "Building relief")
            build(stage/kind, kind, data, center, close, extra[kind], fine[kind])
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
    if pack and (pack/"color/credit.txt").exists():
        ground = "Local terrain" if "height" in layers else "Global terrain"
        notice = ground + " and aerial detail · " + (pack/"color/credit.txt").read_text()
    print("coverage: " + notice, flush=True)
    print(f"Flight preparation {time.monotonic()-start:.2f}s, {pack}", flush=True)
    if command:
        os.execvp(command[0], command)


if __name__ == "__main__":
    launch(*map(float, sys.argv[1:3]), sys.argv[3:])
