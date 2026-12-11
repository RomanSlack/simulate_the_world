#!/usr/bin/env python3
"""S13 analysis: ladder errors (engine and each level vs brute force, two observers),
GPU timing per band (full-clock frames only), pop, shimmer, wind; charts and contact sheets.

Usage: python3 analyze.py [ladder] [bench TAG...] [pop TAG...] [shimmer] [wind] [all]
Writes summary-*.json and chart/sheet images into $S13_OUT (default /data/stw/out/s13b).
"""
import bisect, datetime, glob, json, os, sys

import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from PIL import Image

OUT = os.environ.get("S13_OUT") or "/data/stw/out/s13b"
LAD = os.path.join(OUT, "ladder")
FULL_CLOCK_MHZ = 2500
BANDS = ["10 km-2 km", "2 km-300 m", "300-50 m", "50-5 m", "5-0.5 m", "0.5-0.1 m"]
LADDER = [10000.0, 2000.0, 300.0, 50.0, 5.0, 0.5, 0.1]
BUDGET_MS = 2.0


def load_f32(path, w, h):
    return np.fromfile(path, dtype=np.float32).reshape(h, w, 3)


def aces(x):
    return np.clip((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0, 1)


def srgb_enc(c):
    return np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(np.maximum(c, 1e-9), 1 / 2.4) - 0.055)


def srgb_dec(c):
    return np.where(c <= 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))


M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
D65 = np.array([0.95047, 1.0, 1.08883])


def lab(xyz, white):
    t = xyz / white
    f = np.where(t > (6 / 29) ** 3, np.cbrt(t), t / (3 * (6 / 29) ** 2) + 4 / 29)
    return np.stack([116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])], -1)


def observe(lin, obs, meta):
    """Return (luma 0-255 or L*, Lab) for an observer: camera = exposure + ACES + sRGB; eye = CIELAB
    adapted to a white Lambertian card under the scene's sun and sky."""
    if obs == "cam":
        disp = srgb_enc(aces(lin * meta["exposure"]))
        y8 = 255 * (disp @ np.array([0.2126, 0.7152, 0.0722]))
        return y8, lab(srgb_dec(disp) @ M.T, D65)
    es = np.array(meta["esun"]) * meta["sun"][2] + np.array(meta["esky"])
    yw = (es @ np.array([0.2126, 0.7152, 0.0722])) / np.pi
    l = lab(lin @ M.T, D65 * yw)
    return l[..., 0], l


def ground_mask(meta, w, h):
    c = meta["cam"]
    fwd, right, up = np.array(c["fwd"]), np.array(c["right"]), np.array(c["up"])
    tanh = np.tan(np.radians(c["fov"]) / 2)
    asp = c["w"] / c["h"]
    xs = (2 * (np.arange(w) + 0.5) / w - 1) * tanh * asp
    ys = (1 - 2 * (np.arange(h) + 0.5) / h) * tanh
    dz = fwd[2] + xs[None, :] * right[2] + ys[:, None] * up[2]
    return dz < -1e-4


def footprint_map(meta, w, h):
    """per-pixel E0/E1 footprint (m) as in raster.wgsl: dist / (P sqrt(sin(grazing)))"""
    c = meta["cam"]
    fwd, right, up, pos = np.array(c["fwd"]), np.array(c["right"]), np.array(c["up"]), np.array(c["pos"])
    tanh = np.tan(np.radians(c["fov"]) / 2)
    asp = c["w"] / c["h"]
    ppr = c["h"] * 0.5 / tanh
    xs = (2 * (np.arange(w) + 0.5) / w - 1) * tanh * asp
    ys = (1 - 2 * (np.arange(h) + 0.5) / h) * tanh
    d = fwd[None, None, :] + xs[None, :, None] * right[None, None, :] + ys[:, None, None] * up[None, None, :]
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    dz = np.minimum(d[..., 2], -1e-6)
    t = -pos[2] / dz
    dist = t
    return dist / (ppr * np.sqrt(np.maximum(-dz, 0.02)))


def down(img, s):
    h, w = img.shape[0] // s, img.shape[1] // s
    return img[: h * s, : w * s].reshape(h, s, w, s, -1).mean((1, 3))


def blocks(a, b=16):
    h, w = a.shape[0] // b, a.shape[1] // b
    return a[: h * b, : w * b].reshape(h, b, w, b, *a.shape[2:])


def compare(eng, ref, mask, obs, meta):
    """Errors of an engine image (already at reference resolution) vs the reference on meadow pixels."""
    lum = np.array([0.2126, 0.7152, 0.0722])
    out = {}
    m = mask
    if m.sum() < 100:
        return None
    le, lr = eng @ lum, ref @ lum
    out["rel_mean_pct"] = 100 * (le[m].mean() - lr[m].mean()) / lr[m].mean()
    be, br, bm = blocks(le), blocks(lr), blocks(m.astype(float))
    full = bm.mean((1, 3)) > 0.99
    if full.sum() >= 1:
        rel = (be.mean((1, 3)) - br.mean((1, 3))) / br.mean((1, 3))
        r = np.abs(rel[full])
        out["rel_block_p95_pct"] = 100 * float(np.percentile(r, 95))
        out["rel_block_max_pct"] = 100 * float(r.max())
        out["blocks"] = int(full.sum())
    ye, le_ab = observe(eng, obs, meta)
    yr, lr_ab = observe(ref, obs, meta)
    # pixel-mean display step: includes the tone curve's bias on per-pixel noise and texture (Jensen),
    # so a noisy reference reads darker than its mean; kept for information only
    out["luma_step_px"] = float(ye[m].mean() - yr[m].mean())
    # footprint step (the gated number): display value of the linear mean over 8 x 8 reference-pixel
    # blocks (masked), engine minus reference, weighted by meadow pixels per block
    b8 = 8
    mb = blocks(m.astype(float), b8)
    cnt = mb.sum((1, 3))
    ok = cnt >= 0.25 * b8 * b8
    if ok.sum() >= 1:
        me = (blocks(eng, b8) * mb[..., None]).sum((1, 3)) / np.maximum(cnt, 1)[..., None]
        mr = (blocks(ref, b8) * mb[..., None]).sum((1, 3)) / np.maximum(cnt, 1)[..., None]
        ybe, lbe = observe(me, obs, meta)
        ybr, lbr = observe(mr, obs, meta)
        wgt = cnt[ok]
        out["luma_step"] = float(((ybe - ybr)[ok] * wgt).sum() / wgt.sum())  # 8-bit levels (cam) or L* (eye)
        out["luma_step_abs_p95"] = float(np.percentile(np.abs(ybe - ybr)[ok], 95))
        out["dE_block_mean"] = float((np.linalg.norm(lbe - lbr, axis=-1)[ok] * wgt).sum() / wgt.sum())
    if full.sum() >= 1:
        sd_e = blocks(ye).std((1, 3))[full].mean()
        sd_r = blocks(yr).std((1, 3))[full].mean()
        out["texture_ratio"] = float(sd_e / max(sd_r, 1e-6))
    out["dE_pixel_mean"] = float(np.linalg.norm(le_ab - lr_ab, axis=-1)[m].mean())
    return out


def ladder():
    res = {}
    for jf in sorted(glob.glob(os.path.join(LAD, "*.json"))):
        tag = os.path.basename(jf)[:-5]
        meta = json.load(open(jf))
        c = meta["cam"]
        w, h, rw, rh = c["w"], c["h"], meta["ref_w"], meta["ref_h"]
        s = w // rw
        ref = load_f32(os.path.join(LAD, tag + "-ref.f32"), rw, rh)
        mask = ground_mask(meta, rw, rh) & (ref.sum(-1) > 0)  # s13b: --refmax leaves far pixels untraced
        sun, obs, dist = tag.split("-")[0], tag.split("-")[1], float(tag.split("-", 2)[2])
        r = {"sun": sun, "obs": obs, "dist": dist, "ref_spp": meta["ref_spp"], "ref_seconds": meta["ref_seconds"], "blades": meta.get("eng_blades")}
        for vn in ["eng", "e0", "e1"]:
            p = os.path.join(LAD, f"{tag}-{vn}.f32")
            if not os.path.exists(p):
                continue
            e = down(load_f32(p, w, h), s)
            r[vn] = compare(e, ref, mask, obs, meta)
        # E0 vs E1 step (the handoff) at this view, on meadow pixels
        p0, p1 = os.path.join(LAD, f"{tag}-e0.f32"), os.path.join(LAD, f"{tag}-e1.f32")
        if os.path.exists(p0) and os.path.exists(p1):
            e0, e1 = down(load_f32(p0, w, h), s), down(load_f32(p1, w, h), s)
            fp = footprint_map(meta, rw, rh)
            blend = mask & (fp >= 0.12) & (fp <= 0.25)
            r["e1_vs_e0"] = compare(e1, e0, blend, obs, meta)
            r["blend_px"] = int(blend.sum())
        res[tag] = r
        def f(x, k):
            return "-" if not x or k not in x else f"{x[k]:+.2f}"
        print(f"{tag:22s} eng rel {f(r.get('eng'), 'rel_mean_pct'):>7s}%  step {f(r.get('eng'), 'luma_step'):>6s}  dE {f(r.get('eng'), 'dE_block_mean'):>6s}  tex {f(r.get('eng'), 'texture_ratio'):>6s} | e0 {f(r.get('e0'), 'rel_mean_pct'):>7s}% e1 {f(r.get('e1'), 'rel_mean_pct'):>7s}%  e1-e0 step {f(r.get('e1_vs_e0'), 'luma_step')}")
    json.dump(res, open(os.path.join(OUT, "summary-ladder.json"), "w"), indent=1)
    sheets(res)
    chart_errors(res)
    return res


def sheets(res):
    for sun in ["a", "b"]:
        for obs in ["cam", "eye"]:
            rows = []
            for d in LADDER:
                tag = f"{sun}-{obs}-{d:g}"
                pe, pr = os.path.join(LAD, tag + "-eng.png"), os.path.join(LAD, tag + "-ref.png")
                if not (os.path.exists(pe) and os.path.exists(pr)):
                    continue
                ref = Image.open(pr).convert("RGB")
                eng = Image.open(pe).convert("RGB").resize(ref.size, Image.BOX)
                rows.append((d, eng, ref))
            if not rows:
                continue
            tw = 480
            th = int(tw * rows[0][1].size[1] / rows[0][1].size[0])
            sheet = Image.new("RGB", (2 * tw + 90, th * len(rows)), (20, 20, 20))
            from PIL import ImageDraw
            dr = ImageDraw.Draw(sheet)
            for i, (d, e, r) in enumerate(rows):
                sheet.paste(e.resize((tw, th), Image.LANCZOS), (90, i * th))
                sheet.paste(r.resize((tw, th), Image.LANCZOS), (90 + tw, i * th))
                lab_ = f"{d:g} m" if d < 1000 else f"{d / 1000:g} km"
                dr.text((6, i * th + th // 2 - 6), lab_, fill=(230, 230, 230))
            dr.text((95, 2), "engine", fill=(255, 255, 0))
            dr.text((95 + tw, 2), "brute-force reference", fill=(255, 255, 0))
            p = os.path.join(OUT, f"sheet-ladder-{sun}-{obs}.jpg")
            sheet.save(p, quality=86)
            print("wrote", p, os.path.getsize(p) // 1024, "KB")


def chart_errors(res):
    fig, axs = plt.subplots(1, 4, figsize=(19, 4.4))
    for sun, mk in [("a", "o"), ("b", "s")]:
        for obs, col in [("cam", "#2a6f97"), ("eye", "#b5651d")]:
            ds, rel, p95, step, dh, hand = [], [], [], [], [], []
            for d in LADDER:
                r = res.get(f"{sun}-{obs}-{d:g}")
                if not r or not r.get("eng"):
                    continue
                ds.append(d)
                rel.append(r["eng"]["rel_mean_pct"])
                p95.append(r["eng"].get("rel_block_p95_pct", np.nan))
                step.append(r["eng"]["luma_step"])
                if r.get("e1_vs_e0") and "luma_step" in r["e1_vs_e0"]:
                    dh.append(d)
                    hand.append(r["e1_vs_e0"]["luma_step"])
            if not ds:
                continue
            lbl = f"sun {sun}, {obs}"
            ls = "-" if sun == "a" else "--"
            axs[0].plot(ds, rel, marker=mk, color=col, label=lbl, ls=ls)
            axs[1].plot(ds, p95, marker=mk, color=col, label=lbl, ls=ls)
            axs[2].plot(ds, step, marker=mk, color=col, label=lbl, ls=ls)
            if dh:
                axs[3].plot(dh, hand, marker=mk, color=col, label=lbl, ls=ls)
    for ax, t, gate in [(axs[0], "mean luminance error vs reference (%)", 3), (axs[1], "block |error| p95 (%)", 8), (axs[2], "footprint luma step vs reference\n(8-bit levels; eye: L*)", 2), (axs[3], "E1 minus E0 in the blend band\n(handoff step, levels; eye: L*)", 0.5)]:
        ax.set_xscale("log")
        ax.invert_xaxis()
        ax.set_xlabel("camera distance to the hero blade (m)")
        ax.set_title(t, fontsize=10)
        ax.axhline(gate, color="#c0392b", lw=0.8, ls=":")
        if ax is not axs[1]:
            ax.axhline(-gate, color="#c0392b", lw=0.8, ls=":")
        ax.grid(alpha=0.3)
    axs[0].legend(fontsize=8)
    fig.suptitle("S13 engine vs brute-force reference per distance (red: ADR 0010 gates)" + (os.environ.get("S13_CHART_NOTE") or ""))
    fig.tight_layout()
    p = os.path.join(OUT, "chart-ladder-error.png")
    fig.savefig(p, dpi=90)
    print("wrote", p)


def load_pstate(path):
    rows = []
    if not os.path.exists(path):
        return rows
    for line in open(path):
        p = [x.strip() for x in line.split(",")]
        if len(p) < 4:
            continue
        try:
            t = datetime.datetime.strptime(p[0], "%Y/%m/%d %H:%M:%S.%f").timestamp() * 1e3
            rows.append((t, p[1], float(p[2].split()[0])))
        except ValueError:
            pass
    return rows


def pct(v, q):
    s = sorted(v)
    return s[round((len(s) - 1) * q)] if s else float("nan")


def bench(tags):
    out = {}
    fig, ax = plt.subplots(figsize=(11, 4.4))
    for tag in tags:
        frames = [json.loads(l) for l in open(os.path.join(OUT, f"bench-{tag}.jsonl"))]
        ps = load_pstate(os.path.join(OUT, f"pstate-{tag}.csv"))
        pt = [r[0] for r in ps]
        for f in frames:
            f["pstate"], f["clock"] = "?", 0.0
            if ps:
                i = min(bisect.bisect_left(pt, f["wall_ms"]), len(ps) - 1)
                j = max(i - 1, 0)
                k = i if abs(pt[i] - f["wall_ms"]) < abs(pt[j] - f["wall_ms"]) else j
                f["pstate"], f["clock"] = ps[k][1], ps[k][2]
        ok = [f for f in frames if f["pstate"] == "P0" and f["clock"] >= FULL_CLOCK_MHZ]
        bands = {}
        for b in range(6):
            fs = [f for f in ok if f["band"] == b]
            if not fs:
                continue
            t = [f["total"] for f in fs]
            bands[BANDS[b]] = {
                "frames": len([f for f in frames if f["band"] == b]), "full_clock": len(fs),
                "p50": pct(t, .5), "p99": pct(t, .99), "max": max(t),
                "gen_p99": pct([f["gen"] for f in fs], .99), "shadow_p99": pct([f["shadow"] for f in fs], .99),
                "main_p99": pct([f["main"] for f in fs], .99), "comp_p99": pct([f["comp"] for f in fs], .99),
                "blades_max": max(sum(f["blades"][:4]) for f in fs),
            }
        allt = [f["total"] for f in ok]
        out[tag] = {"frames": len(frames), "full_clock": len(ok), "clock_median": float(np.median([f["clock"] for f in ok])) if ok else 0,
                    "p99_all": pct(allt, .99), "max_all": max(allt) if allt else None, "bands": bands}
        ax.plot([f["dist"] for f in ok], [f["total"] for f in ok], lw=0.8, label=f"{tag} (p99 {pct(allt, .99):.2f} ms)")
        print(tag, json.dumps(out[tag], indent=1))
    ax.set_xscale("log")
    ax.invert_xaxis()
    ax.axhline(BUDGET_MS, color="#c0392b", ls=":", lw=1, label=f"proposed grass slice {BUDGET_MS} ms")
    ax.set_xlabel("camera distance to the hero blade (m)")
    ax.set_ylabel("GPU ms (gen + shadow + raster + E1/composite)")
    ax.set_title("S13 meadow GPU time along the 10 km to 0.1 m approach, 1920x1080, full-clock frames only")
    ax.grid(alpha=0.3)
    ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-bench.png"), dpi=90)
    json.dump(out, open(os.path.join(OUT, "summary-bench.json"), "w"), indent=1)


def pop(tags):
    out = {}
    fig, ax = plt.subplots(figsize=(11, 4))
    for tag in tags:
        rows = [json.loads(l) for l in open(os.path.join(OUT, f"pop-{tag}.jsonl"))]
        bands = {}
        for b in range(6):
            rs = [r for r in rows if r["band"] == b]
            if rs:
                bands[BANDS[b]] = {"pop_mean": float(np.mean([r["pop_mean"] for r in rs])), "pop_worst": max(r["pop_mean"] for r in rs),
                                   "gt2_p99": pct([r["pop_gt2_frac"] for r in rs], .99), "motion_mean": float(np.mean([r["motion_mean"] for r in rs]))}
        out[tag] = bands
        ax.plot([r["dist"] for r in rows], [r["pop_mean"] for r in rows], lw=0.8, label=f"{tag} pop")
        ax.plot([r["dist"] for r in rows], [r["motion_mean"] for r in rows], lw=0.8, alpha=0.5, label=f"{tag} camera motion")
        print(tag, json.dumps(bands, indent=1))
    ax.set_xscale("log")
    ax.set_yscale("log")
    ax.invert_xaxis()
    ax.set_xlabel("camera distance (m)")
    ax.set_ylabel("mean |dY'| per frame (8-bit)")
    ax.set_title("S13 popping (LOD change only) vs camera motion, per frame")
    ax.grid(alpha=0.3)
    ax.legend(fontsize=8)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-pop.png"), dpi=90)
    json.dump(out, open(os.path.join(OUT, "summary-pop.json"), "w"), indent=1)


def wind():
    meta = json.load(open(os.path.join(OUT, "wind.json")))
    w, h = meta["w"], meta["h"]
    fr = meta["frames"]
    rw, rh = fr[0]["ref_w"], fr[0]["ref_h"]
    s = w // rw
    lum = np.array([0.2126, 0.7152, 0.0722])
    mask = ground_mask({"cam": meta["cam"]}, rw, rh)
    series = {}
    for vn in ["e0", "e1", "ref"]:
        ts = []
        for i in range(len(fr)):
            if vn == "ref":
                img = load_f32(os.path.join(OUT, f"wind-ref-{i:03d}.f32"), rw, rh)
            else:
                img = down(load_f32(os.path.join(OUT, f"wind-{vn}-{i:03d}.f32"), w, h), s)
            b = blocks(img @ lum, 24).mean((1, 3))
            bm = blocks(mask.astype(float), 24).mean((1, 3)) > 0.99
            ts.append(b[bm])
        series[vn] = np.array(ts)
    res = {}
    for a, b in [("e0", "e1"), ("e0", "ref"), ("e1", "ref")]:
        x = series[a] - series[a].mean(0)
        y = series[b] - series[b].mean(0)
        cor = float((x * y).sum() / np.sqrt((x * x).sum() * (y * y).sum()))
        amp = float(x.std() / max(y.std(), 1e-9))
        res[f"{a}_vs_{b}"] = {"corr": cor, "amp_ratio": amp}
    res["rel_modulation"] = {k: float((v - v.mean(0)).std() / v.mean()) for k, v in series.items()}
    print(json.dumps(res, indent=1))
    json.dump(res, open(os.path.join(OUT, "summary-wind.json"), "w"), indent=1)
    fig, ax = plt.subplots(figsize=(9, 3.6))
    k = np.argmax(series["ref"].std(0))
    for vn, col in [("e0", "#2a6f97"), ("e1", "#b5651d"), ("ref", "#333333")]:
        ax.plot([f["t"] for f in fr], series[vn][:, k] / series[vn][:, k].mean(), color=col, label=vn)
    ax.set_xlabel("time (s)")
    ax.set_ylabel("block luminance / mean")
    ax.set_title(f"Gust response of one 48 px block at {meta['dist']:g} m: blades (E0), canopy layer (E1), brute force")
    ax.legend()
    ax.grid(alpha=0.3)
    fig.tight_layout()
    fig.savefig(os.path.join(OUT, "chart-wind.png"), dpi=90)


def shimmer():
    out = {}
    for p in sorted(glob.glob(os.path.join(OUT, "shimmer-*.json"))):
        out[os.path.basename(p)] = json.load(open(p))
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    args = sys.argv[1:] or ["ladder"]
    if "ladder" in args or "all" in args:
        ladder()
    if "bench" in args:
        i = args.index("bench")
        bench([a for a in args[i + 1:] if a not in ("pop", "shimmer", "wind", "ladder")] or ["base"])
    if "pop" in args:
        i = args.index("pop")
        pop([a for a in args[i + 1:] if a not in ("bench", "shimmer", "wind", "ladder")] or ["cam"])
    if "shimmer" in args or "all" in args:
        shimmer()
    if "wind" in args or "all" in args:
        wind()
