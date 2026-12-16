"""Are the quartzite ledges in the 1 m lidar? (ADR 0027 part 2 prerequisite.)

Hillshades the 3DEP 1 m DTM over the Olympus west face and measures:
- the slope distribution of rock-steep ground (bimodal treads/risers = ledges resolved);
- the along-fall-line spectrum of the height residual (peaks at bed/package spacings);
Writes a hillshade jpg (afternoon sun, as vv014) and prints the numbers.
Usage: python hillshade_check.py OUT.jpg
"""
import glob
import sys

import numpy as np
import rasterio
from PIL import Image
from pyproj import Transformer
from rasterio.windows import from_bounds
from scipy import ndimage

LAT0, LAT1, LON0, LON1 = 40.6560, 40.6680, -111.7860, -111.7720  # west face, forest1 window 1 inside
SRC = "/workspace/stw/raw/usgs_3dep_1m/"
tr = Transformer.from_crs(4326, 26912, always_xy=True)
xs, ys = tr.transform([LON0, LON1, LON0, LON1], [LAT0, LAT0, LAT1, LAT1])
x0, x1, y0, y1 = np.floor(min(xs)), np.ceil(max(xs)), np.floor(min(ys)), np.ceil(max(ys))
nx, ny = int(x1 - x0), int(y1 - y0)
z = np.full((ny, nx), np.nan)
used = {}
for pat in ("*Wasatch_L4_2013*", "*2020*", "*2023*"):  # 2013 first (the epoch of the canopy points)
    for t in sorted(glob.glob(SRC + pat)):
        with rasterio.open(t) as r:
            w = from_bounds(x0, y0, x1, y1, r.transform)
            a = r.read(1, window=w, boundless=True, fill_value=np.nan, out_shape=(ny, nx)).astype(np.float64)
            a[(a < -1000) | (a > 10000)] = np.nan
            m = np.isnan(z) & np.isfinite(a)
            if m.any():
                used[t.split("/")[-1]] = int(m.sum())
            z[m] = a[m]
print(f"box {nx} x {ny} m, filled {np.isfinite(z).mean():.3f}; sources {used}")
z = np.where(np.isfinite(z), z, np.nanmean(z))
gy, gx = np.gradient(z)  # rows go north to south in the raster window
gy = -gy
slope = np.degrees(np.arctan(np.hypot(gx, gy)))
asp = np.arctan2(-gx, -gy)  # downslope azimuth from north (east positive)
def hillshade(el, az):
    el, az = np.radians(el), np.radians(az)
    n = np.stack([-gx, -gy, np.ones_like(gx)], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True)
    s = np.array([np.cos(el) * np.sin(az), np.cos(el) * np.cos(az), np.sin(el)])
    return np.clip(n @ s, 0, 1)
hs = hillshade(30.0, 250.0)  # afternoon sun from the WSW, as vv014
Image.fromarray((255 * hs ** 0.8).astype(np.uint8)).save(sys.argv[1], quality=88)

rock = ndimage.uniform_filter(slope, 15) > 40  # steep ground (cliff band)
s = slope[rock]
hist, edges = np.histogram(s, bins=np.arange(30, 91, 5))
print(f"steep share {rock.mean():.3f}; slope p10/50/90 {np.percentile(s, [10, 50, 90]).round(1)}; >60 deg {(s > 60).mean():.3f}; >70 {(s > 70).mean():.3f}")
print("slope histogram 30..90 by 5:", (hist / hist.sum()).round(3).tolist())
# along fall line: rotate so the mean downslope azimuth of the steep ground is +rows, take residuals
az = np.degrees(np.arctan2(np.sin(asp[rock]).mean(), np.cos(asp[rock]).mean()))
zr = ndimage.rotate(z, -(180.0 - az), reshape=True, order=1, cval=np.nan, mode="constant")
mr = ndimage.rotate(rock.astype(float), -(180.0 - az), reshape=True, order=1, cval=0.0) > 0.99
spec, n_prof = 0.0, 0
L = 256
for c in range(0, zr.shape[1], 4):
    col, m = zr[:, c], mr[:, c]
    runs = np.flatnonzero(np.diff(np.r_[0, m.astype(int), 0]))
    for a, b in zip(runs[::2], runs[1::2]):
        for k in range(a, b - L + 1, L // 2):
            p = col[k:k + L]
            if np.isnan(p).any():
                continue
            p = p - np.polyval(np.polyfit(np.arange(L), p, 2), np.arange(L))
            spec = spec + np.abs(np.fft.rfft(p * np.hanning(L))) ** 2
            n_prof += 1
fq = np.fft.rfftfreq(L, 1.0)
spec = spec / max(n_prof, 1)
print(f"downslope azimuth {az:.1f} deg; {n_prof} fall-line profiles of {L} m")
lf, ls = np.log(fq[2:60]), np.log(spec[2:60])
b, a = np.polyfit(lf, ls, 1)
resid = ls - (a + b * lf)
print(f"height spectrum slope {b:.2f} (fbm-like if smooth); residual peaks (period m: dB):",
      [(round(1 / fq[2 + i], 1), round(10 * resid[i] / np.log(10), 1)) for i in np.argsort(resid)[::-1][:6]])
for per in (1.5, 3.0, 6.0, 12.0, 24.0):
    i = np.argmin(np.abs(1 / fq[1:] - per)) + 1
    print(f"  period {per:5.1f} m: residual {10 * (np.log(spec[i]) - (a + b * np.log(fq[i]))) / np.log(10):+.1f} dB, rms amplitude {np.sqrt(2 * spec[i] / (np.hanning(L) ** 2).sum()):.3f} m")
