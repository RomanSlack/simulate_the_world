#!/usr/bin/env python3
"""measure.py DIR [DIR_BEFORE]: every <clip>.rgb/.depth/.jsonl in DIR (written by the patch.py hook) -> DIR/result.json,
result.txt, <clip>-worst.jpg (5 consecutive frames, the build before below), <clip>.mp4. After bench/motion/measure.py.
Every second pixel of frame t is moved into frames t-1 and t+1 with its own depth and the three cameras. 8-bit luma levels:
  flicker  mean |L_t - mean of the two moved neighbours| where the depth agrees in both; p99 the same
  spark    share (%) more than 12 levels outside the 3x3 range of BOTH neighbours, same sign: one-frame blinks, crawling dots
  pop      share (%) more than 12 levels outside the 3x3 range of the frame before
  geo      share (%) whose depth was not near that point in the frame before (its floor is real disocclusion)
  dots     pure black pixels (all channels <= 3) with a bright 5x5 surround (median above 30), per frame
  same     frames identical to the one before while the camera moves
Wind sway has no motion vector and counts as flicker: compare builds, not clips."""
import json, os, subprocess, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFont
BANDS = [("<10m", 0, 10), ("10-50m", 10, 50), ("50-200m", 50, 200), ("0.2-1km", 200, 1e3), (">1km", 1e3, 1e8), ("sky", 1e8, 9e99)]
TILE, KEYS = 20, ("flicker", "spark", "pop", "geo", "step")  # TILE in half-resolution pixels
LUM = np.array([.2126, .7152, .0722], np.float32)


def nb(a, r, f):
    p = np.pad(a, r, mode="edge"); out = a.copy()
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            f(out, p[r + dy:r + dy + a.shape[0], r + dx:r + dx + a.shape[1]], out=out)
    return out


class Clip:
    def __init__(s, d, name):
        p = str(Path(d) / name); s.meta = [json.loads(l) for l in open(p + ".jsonl")]; s.w, s.h = s.meta[0]["size"]; n = len(s.meta)
        s.C = np.memmap(p + ".rgb", np.uint8, "r", shape=(n, s.h, s.w, 3)); s.D = np.memmap(p + ".depth", np.float32, "r", shape=(n, s.h // 2, s.w // 2))
        s.M = [np.array(m["vp_cols"]).reshape(4, 4).T for m in s.meta]; s.cam = [np.array(m["cam"]) for m in s.meta]; s.n = n

    def luma(s, t): return s.C[t].astype(np.float32) @ LUM


def frame(a):
    d, name, t = a; s = Clip(d, name); w, h = s.w, s.h; hh, hw = s.D.shape[1:]
    y, x = np.mgrid[0:hh, 0:hw]; nx, ny = (2 * x + .5) / w * 2 - 1, 1 - (2 * y + .5) / h * 2; z = s.D[t].astype(np.float64)
    P = np.linalg.inv(s.M[t]) @ np.stack([nx, ny, z, np.ones_like(z)]).reshape(4, -1); W = np.where(z.ravel() > 0, P[3], 0)
    dist = np.where(W != 0, np.linalg.norm(P[:3], axis=0) / np.where(W != 0, np.abs(W), 1), 1e12).reshape(hh, hw)
    L1 = s.luma(t)[::2, ::2]; got = []
    for o in (t - 1, t + 1):
        c = s.M[o] @ np.vstack([P[:3] + (s.cam[t] - s.cam[o])[:, None] * W, W]); cw = np.where(np.abs(c[3]) > 1e-12, c[3], 1e-12)
        front = (cw > 0) if np.median(P[3]) >= 0 else (cw < 0)
        qx, qy, qz = ((c[0] / cw * .5 + .5) * w).reshape(hh, hw), ((.5 - c[1] / cw * .5) * h).reshape(hh, hw), (c[2] / cw).reshape(hh, hw)
        ok = front.reshape(hh, hw) & (qx > 4) & (qx < w - 5) & (qy > 4) & (qy < h - 5)
        lo, hi = nb(np.array(s.D[o]), 3, np.minimum), nb(np.array(s.D[o]), 3, np.maximum)
        ix, iy = np.clip(np.nan_to_num(qx / 2), 0, hw - 1).astype(int), np.clip(np.nan_to_num(qy / 2), 0, hh - 1).astype(int)
        sky = z <= 0; match = ok & np.where(sky, lo[iy, ix] <= 0, (qz >= lo[iy, ix] * .97) & (qz <= hi[iy, ix] * 1.03))
        L = s.luma(o); fx, fy = np.clip(np.nan_to_num(qx) - .5, 0, w - 2), np.clip(np.nan_to_num(qy) - .5, 0, h - 2); X, Y = fx.astype(int), fy.astype(int); u, v = fx - X, fy - Y
        B = (L[Y, X] * (1 - u) + L[Y, X + 1] * u) * (1 - v) + (L[Y + 1, X] * (1 - u) + L[Y + 1, X + 1] * u) * v
        l3, h3 = nb(L, 1, np.minimum), nb(L, 1, np.maximum); RX, RY = np.clip(np.nan_to_num(qx), 0, w - 1).astype(int), np.clip(np.nan_to_num(qy), 0, h - 1).astype(int)
        got.append((ok, match, B, np.minimum(L1 - l3[RY, RX], 0) + np.maximum(L1 - h3[RY, RX], 0)))
    (ok0, m0, B0, e0), (ok1, m1, B1, e1) = got; both = m0 & m1
    F = np.abs(L1 - (B0 + B1) / 2); spark = both & (np.abs(e0) > 12) & (np.abs(e1) > 12) & (e0 * e1 > 0); pop = m0 & (np.abs(e0) > 12); geo = ok0 & ~m0
    C = np.array(s.C[t]); black = C.max(2) <= 3; dots = 0
    if black.any():
        L = s.luma(t); yy, xx = np.nonzero(black[2:-2, 2:-2]); pick = np.arange(len(yy))[::max(1, len(yy) // 20000)]
        dots = sum(np.median(L[a:a + 5, b:b + 5]) > 30 for a, b in zip(yy[pick], xx[pick])) * len(yy) / max(len(pick), 1)
    r = {"t": t, "dots": float(dots), "black": float(black.mean()), "same": bool((C == s.C[t - 1]).all())}
    ground = both & (dist < 1e8); r["hist"] = np.histogram(F[ground], bins=np.append(np.arange(0, 64, .25), 1e9))[0].tolist()
    for nme, a0, a1 in BANDS:
        b = (dist >= a0) & (dist < a1); r[nme] = [int((b & ok0).sum()), int((b & both).sum()), float(F[b & both].sum()), int((spark & b).sum()), int((pop & b).sum()), int((geo & b).sum())]
    th, tw = hh // TILE, hw // TILE; tile = lambda q: q[:th * TILE, :tw * TILE].astype(np.float32).reshape(th, TILE, tw, TILE).mean((1, 3))
    return r, np.stack([tile(np.where(both, F, 0)), tile(spark), tile(pop), tile(geo), np.abs(tile(np.where(m0, L1 - B0, 0)))])


def excess(V):  # above the same tile a few frames around it
    p = np.pad(V, ((6, 6), (0, 0), (0, 0)), mode="reflect")
    return V - np.sort(np.stack([p[6 + o:6 + o + len(V)] for o in (-6, -5, -4, -3, -2, 2, 3, 4, 5, 6)]), axis=0)[6]


def font(n):
    try: return ImageFont.load_default(n)
    except TypeError: return ImageFont.load_default()


def sheet(new, old, ev, out, names):
    cw, ch, k = 200, 120, 2
    im = Image.new("RGB", (5 * (cw * k + 4), len(ev) * (18 + (ch * k + 4) * (2 if old else 1)))); dr = ImageDraw.Draw(im); y = 0
    for e in ev:
        x0, y0 = min(max(e["x"] - cw // 2, 0), new.w - cw), min(max(e["y"] - ch // 2, 0), new.h - ch)
        e["box"] = [x0, y0, cw, ch]
        dr.text((4, y + 1), f"{e['kind']} {e['v']} (before {e['old']})  {e['s']} s, frame {e['t']} is column 3, box {x0},{y0} {cw}x{ch}.  Rows: {names}", fill=(255, 230, 0), font=font(13)); y += 18
        for c in (new, old) if old else (new,):
            for j, t in enumerate(range(e["t"] - 2, e["t"] + 3)):
                if 0 <= t < c.n: im.paste(Image.fromarray(np.array(c.C[t, y0:y0 + ch, x0:x0 + cw])).resize((cw * k, ch * k), Image.NEAREST), (j * (cw * k + 4), y))
            y += ch * k + 4
    im.save(out, quality=82)


def mp4(c, name, commit, out):
    sec = c.n / 33.0; fr = Image.new("RGBA", (c.w, 26), (0, 0, 0, 150)); ImageDraw.Draw(fr).text((8, 4), f"Simulate the World, headless output of the live engine, build {commit}, flight check: {name}" + (" (played at twice the Dive speed)" if name in ("dive", "drop") else ""), fill=(255, 255, 255, 255), font=font(15))
    cap = out + ".cap.png"; fr.save(cap); br = int(min(7000, 31000 / sec))
    p = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{c.w}x{c.h}", "-r", "33", "-i", "-", "-i", cap, "-filter_complex", f"overlay=0:{c.h - 26}",
        "-c:v", "libx264", "-preset", "medium", "-threads", "4", "-b:v", f"{br}k", "-maxrate", f"{int(br * 1.2)}k", "-bufsize", f"{br}k", "-pix_fmt", "yuv420p", "-movflags", "+faststart", out], stdin=subprocess.PIPE)
    for t in range(c.n): p.stdin.write(c.C[t].tobytes())
    p.stdin.close(); p.wait(); os.remove(cap)


def main(d, before=None):
    d = Path(d); R = {}; txt = []; B = json.loads((Path(before) / "result.json").read_text()) if before else {}
    with ProcessPoolExecutor(int(os.environ.get("MEASURE_JOBS", 8))) as ex:
        for f in sorted(d.glob("*.jsonl")):
            name = f.stem; c = Clip(d, name); r = list(ex.map(frame, [(str(d), name, t) for t in range(1, c.n - 1)], chunksize=4)); T = np.stack([q[1] for q in r], 1); r = [q[0] for q in r]
            np.savez_compressed(d / f"{name}-tiles.npz", T=T.astype(np.float16)); J = {"frames": c.n, "bands": {}}
            tot = np.zeros(6)
            for nme, *_ in BANDS:
                a = np.array([q[nme] for q in r], float).sum(0)
                if nme != "sky": tot += a
                if a[1] > 2e4: J["bands"][nme] = {"flicker": round(a[2] / a[1], 3), "spark": round(100 * a[3] / a[1], 3), "pop": round(100 * a[4] / max(a[1], 1), 3), "geo": round(100 * a[5] / a[0], 2)}
            H = np.array([q["hist"] for q in r]).sum(0); J["flicker"] = round(tot[2] / tot[1], 3); J["p99"] = float(np.searchsorted(np.cumsum(H) / H.sum(), .99) * .25)
            J["spark"], J["pop"], J["geo"] = round(100 * tot[3] / tot[1], 3), round(100 * tot[4] / tot[1], 3), round(100 * tot[5] / tot[0], 2)
            J["dots"] = round(float(np.mean([q["dots"] for q in r])), 1); J["black_max"] = round(100 * max(q["black"] for q in r), 3); J["same"] = sum(q["same"] for q in r)
            J["missing"] = max(m["missing"] for m in c.meta); J["flicker_t"] = [round(float(v), 2) for v in T[0].mean((1, 2))]
            lim = {"flicker": 4, "spark": .05, "pop": .15, "geo": .15, "step": 4}; E = {k: excess(T[i]) for i, k in enumerate(KEYS)}
            J["spikes"] = {k: int((E[k] > lim[k]).sum()) for k in KEYS}
            J["spike_frames"] = {k: [[int(t) + 1, int(n)] for t, n in sorted(enumerate((E[k] > lim[k]).sum((1, 2))), key=lambda q: -q[1])[:5] if n >= 6] for k in KEYS}
            o, To = None, None
            if before and (Path(before) / f"{name}.rgb").exists():
                o = Clip(before, name); To = np.load(Path(before) / f"{name}-tiles.npz")["T"].astype(np.float32)
                if To.shape != T.shape: o = To = None
            ev = []
            def take(kind, V, i, cnt):
                V = V.copy()
                for _ in range(cnt):
                    t, y, x = np.unravel_index(np.argmax(V), V.shape)
                    if V[t, y, x] <= lim[KEYS[i]] * .4: break
                    ev.append({"kind": kind, "t": int(t) + 1, "s": round((int(t) + 1) / 33.0, 2), "x": int((x + .5) * 2 * TILE), "y": int((y + .5) * 2 * TILE), "v": round(float(T[i, t, y, x]), 2), "old": round(float(To[i, t, y, x]), 2) if To is not None else "-"})
                    V[max(0, t - 12):t + 13, max(0, y - 2):y + 3, max(0, x - 3):x + 4] = 0
            if To is not None:  # sustained worsening, 8-frame means, then single-frame ones
                run8 = lambda V: np.stack([V[max(0, t - 4):t + 4].mean(0) for t in range(len(V))])
                for i in (0, 1): take(KEYS[i] + " worse", run8(T[i] - To[i]), i, 2)
            take("pop spike", E["pop"], 2, 2); take("geo spike", E["geo"], 3, 1); take("step spike", E["step"], 4, 1)
            sheet(c, o, ev, d / f"{name}-worst.jpg", f"{d.name}" + (f" above, {Path(before).name} below" if o else "")); J["events"] = ev; R[name] = J; mp4(c, name, d.name, str(d / f"{name}.mp4"))
            K = B.get(name); w = lambda k: f"{J[k]} ({K[k]})" if K else f"{J[k]}"
            txt.append(f"{name:8} " + "  ".join(f"{k} {w(k)}" for k in ("flicker", "p99", "spark", "pop", "geo", "dots", "black_max", "same", "missing")))
            for b, v in J["bands"].items(): q = K["bands"].get(b) if K else None; txt.append(f"   {b:8} " + "  ".join(f"{k} {v[k]}" + (f" ({q[k]})" if q else "") for k in v))
            txt.append(f"   spikes {J['spikes']}" + (f" before {K['spikes']}" if K else "") + f" frames {J['spike_frames']}")
            (d / "result.json").write_text(json.dumps(R)); (d / "result.txt").write_text("\n".join(txt) + "\n"); print("\n".join(txt[-(len(J["bands"]) + 2):]), flush=True)


if __name__ == "__main__": main(*sys.argv[1:3])
