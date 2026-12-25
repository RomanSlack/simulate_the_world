"""Radiance of the whole frame, the sky and the land in shade in one STW_DUMP_LIGHT shot.
usage: hour_0800.py SHOT_DIR OUT_STEM. Prints one line; writes OUT_STEM.jpg."""
import glob, json, re, sys
import numpy as np
from PIL import Image

d, stem = sys.argv[1:3]
f = glob.glob(d + "/*shot-00000.view.json")[0][:-len(".view.json")]
v = json.load(open(f + ".view.json")); w, h = v["w"], v["h"]
rd = lambda ext, t, n: np.fromfile(f"{f}.{ext}", t).reshape(h, w, n)
log = open(stem + ".log").read()
pre = float(re.search(r"pre_exposure ([0-9.e+-]+)", log)[1]); ev = re.findall(r"ev100 ([0-9.-]+)", log)[-1]
hdr = rd("hdr.f16x4", np.float16, 4)[..., :3].astype(np.float32) / pre
z = rd("depth.f32", np.float32, 1)[..., 0]; sky = z == 0  # reversed z, sky at 0
sv = rd("sunvis.f32", np.float32, 1)[..., 0]
n = rd("tnormal.rgb10a2", np.uint32, 1)[..., 0]
nn = np.stack([(n >> s & 1023) / 1023.0 * 2 - 1 for s in (0, 10, 20)], -1)
nl = nn @ np.array(v["sun_dir"], np.float32)
up = np.array(v["camera_ecef"]); up = up / np.linalg.norm(up); tilt = np.degrees(np.arccos(np.clip(nn @ up / np.maximum(np.linalg.norm(nn, axis=-1), 1e-6), -1, 1)))
Y = hdr @ np.array([0.2126, 0.7152, 0.0722], np.float32)
shade = ~sky & ((sv < 0.02) | (nl < 0))
def q(m):
    if m.sum() < 500: return "too few pixels"
    c = np.median(hdr[m], 0); return f"mean {Y[m].mean():.3f} p10 {np.percentile(Y[m],10):.3f} p50 {np.median(Y[m]):.3f} r/g {c[0]/c[1]:.2f} b/g {c[2]/c[1]:.2f}"
edge = sky & np.roll(~sky, -25, 0)  # the 25 rows of sky above the skyline
print(f"{stem.split('/')[-1]}  EV {ev} pre {pre:.4e}\n  frame  {q(np.isfinite(Y))}\n  land   {q(~sky)}\n  shade {shade.sum()/max((~sky).sum(),1):.0%} of land  {q(shade)}\n  shade under 40 deg  {q(shade & (tilt < 40))}\n  shade over 55 deg  {q(shade & (tilt > 55))}\n  sky at the skyline  {q(edge)}\n  shade p50 / skyline sky {np.median(Y[shade])/max(np.median(Y[edge]),1e-9) if edge.any() else 0:.3f}")
Image.open(f + ".ppm").save(stem + ".jpg", quality=88)
