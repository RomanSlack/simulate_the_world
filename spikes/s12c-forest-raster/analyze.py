"""S12 analysis: engine vs brute-force reference per distance band, through two observers.

Usage:
  python analyze.py cmp <ref_tag> <eng_tag> [--ref2 <tag>] [--expo-from <tag>] [--log results.jsonl]
  python analyze.py sheet <out.jpg> <tag> [<tag> ...]          contact sheet of previews
Images are read from the first of $STW_DATA/spikes/{s12c-l40s,s12b-l40s,s12b}/img/<tag>.f32 (+ .json)
that holds the tag (S12c engine images come from the pod; references are S12's, in s12b/img).

Observers:
  camera: fixed exposure per sun (0.18 / mean reference luminance at the exposure tag), sRGB, 8-bit.
  eye:    rendered separately at 1 arcmin per pixel (960x540, 9 deg); errors as Weber contrast
          (relative luminance) of 2 arcmin blocks, the scale the eye resolves at photopic levels.
"""
import json
import os
import sys

import numpy as np

DIRS = [os.path.join(os.environ.get("STW_DATA", "/data/stw"), "spikes", d, "img") for d in ("s12c-l40s", "s12b-l40s", "s12b")]


def path(tag, ext=".f32"):
    for d in DIRS:
        if os.path.exists(os.path.join(d, tag + ext)):
            return os.path.join(d, tag + ext)
    return os.path.join(DIRS[0], tag + ext)
Y = np.array([0.2126729, 0.7151522, 0.0721750])


def load(tag):
    b = open(path(tag), "rb").read()
    w, h = np.frombuffer(b[:8], dtype=np.uint32)
    a = np.frombuffer(b[8:], dtype=np.float32).reshape(h, w, 8)
    meta = json.load(open(path(tag, ".json")))
    return {"rgb": a[..., :3].astype(np.float64), "cov": a[..., 4].astype(np.float64), "j": a[..., 5].astype(np.float64),
            "gnd": a[..., 6].astype(np.float64), "meta": meta, "w": int(w), "h": int(h)}


def srgb8(x):
    x = np.clip(x, 0, 1)
    return 255.0 * np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)


def blocks(img, n):
    h, w = img.shape[:2]
    h2, w2 = h // n * n, w // n * n
    x = img[:h2, :w2]
    return x.reshape(h2 // n, n, w2 // n, n, *x.shape[2:]).mean(axis=(1, 3))


def lab(rgb):
    # linear Rec.709 -> XYZ (D65) -> CIELAB, white = Y 1 after exposure
    M = np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]])
    xyz = rgb @ M.T
    wn = np.array([0.9505, 1.0, 1.089])
    f = lambda t: np.where(t > 0.008856, np.cbrt(t), 7.787 * t + 16 / 116)
    fx, fy, fz = (f(xyz[..., i] / wn[i]) for i in range(3))
    return np.stack([116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)], -1)


def compare(r, e, k, r2=None):
    m = (r["cov"] + r["gnd"]) > 0.5  # non-sky pixels (reference)
    if r["rgb"].shape != e["rgb"].shape:
        raise SystemExit("size mismatch")
    yr = r["rgb"] @ Y
    ye = e["rgb"] @ Y
    out = {}
    out["mask_frac"] = float(m.mean())
    out["mean_rel"] = float(ye[m].mean() / yr[m].mean() - 1.0)
    cr = (r["rgb"][m]).mean(0)
    ce = (e["rgb"][m]).mean(0)
    out["chroma_r"] = [float(x) for x in (ce / ce.sum() - cr / cr.sum())]
    out["dE_mean_color"] = float(np.linalg.norm(lab(ce * k) - lab(cr * k)))
    out["C_ref"] = float(r["cov"][m].mean())
    out["C_eng"] = float(e["cov"][m].mean())
    out["J_ref"] = float(r["j"][m].mean())
    out["J_eng"] = float(e["j"][m].mean())
    # camera observer, 8-bit levels
    lr = srgb8(yr * k)
    le = srgb8(ye * k)
    out["luma_ref_mean"] = float(lr[m].mean())
    for n in (16, 4):
        br = blocks(np.where(m, lr, np.nan), n)
        be = blocks(np.where(m, le, np.nan), n)
        ok = ~np.isnan(br)
        d = np.abs(be - br)[ok]
        out[f"block{n}_mad"] = float(d.mean())
        out[f"block{n}_p95"] = float(np.percentile(d, 95))
        out[f"block{n}_mean_step"] = float((be - br)[ok].mean())
        out[f"block{n}_contrast_ratio"] = float(np.nanstd(be) / max(np.nanstd(br), 1e-9))
    out["px_mad"] = float(np.abs(le - lr)[m].mean())
    # Weber (relative luminance) error of 2x2 blocks: for the eye observer render
    br = blocks(np.where(m, yr, np.nan), 2)
    be = blocks(np.where(m, ye, np.nan), 2)
    ok = ~np.isnan(br) & (br > 0)
    out["weber2_mean_abs"] = float(np.abs(be[ok] / br[ok] - 1).mean())
    if r2 is not None:
        y2 = r2["rgb"] @ Y
        l2 = srgb8(y2 * k)
        b1 = blocks(np.where(m, lr, np.nan), 16)
        b2 = blocks(np.where(m, l2, np.nan), 16)
        ok = ~np.isnan(b1)
        out["ref_noise_block16_mad"] = float(np.abs(b1 - b2)[ok].mean())
        out["ref_noise_px_mad"] = float(np.abs(l2 - lr)[m].mean())
        out["ref_noise_mean_rel"] = float(y2[m].mean() / yr[m].mean() - 1.0)
    return out


def exposure(tag):
    r = load(tag)
    m = (r["cov"] + r["gnd"]) > 0.5
    return 0.18 / float((r["rgb"][m] @ Y).mean())


def main():
    a = sys.argv[1:]
    if a[0] == "cmp":
        ref, eng = a[1], a[2]
        opt = dict(zip(a[3::2], a[4::2]))
        r = load(ref)
        e = load(eng)
        k = exposure(opt.get("--expo-from", ref))
        r2 = load(opt["--ref2"]) if "--ref2" in opt else None
        res = compare(r, e, k, r2)
        res.update({"ref": ref, "eng": eng, "k": k, "dist": r["meta"]["dist"], "sun": r["meta"]["sun"], "obs": r["meta"]["obs"]})
        print(json.dumps(res))
        if "--log" in opt:
            with open(opt["--log"], "a") as f:
                f.write(json.dumps(res) + "\n")
    elif a[0] == "sheet":
        from PIL import Image
        out = a[1]
        ims = [Image.open(path(t, ".png")) for t in a[2:]]
        w = 640
        ims = [im.resize((w, int(im.height * w / im.width))) for im in ims]
        H = sum(im.height for im in ims)
        sheet = Image.new("RGB", (w, H))
        y = 0
        for im in ims:
            sheet.paste(im, (0, y))
            y += im.height
        sheet.save(out, quality=88)
    elif a[0] == "grid":
        # grid <out.jpg> [--cols "reference,S12,S12b"] <label>=<ref>:<eng>[:<eng2>...] ...
        # rows of reference | engine(s), exposure from the reference
        from PIL import Image, ImageDraw
        out = a[1]
        specs = a[2:]
        cols = None
        if specs and specs[0] == "--cols":
            cols = specs[1].split(",")
            specs = specs[2:]
        rows = []
        w = 480
        for spec in specs:
            lab, pair = spec.split("=")
            tags = pair.split(":")
            k = exposure(tags[0])
            ims = []
            for t in tags:
                x = load(t)
                im = Image.fromarray(srgb8(x["rgb"] * k).astype(np.uint8)).resize((w, int(x["h"] * w / x["w"])), Image.LANCZOS)
                ims.append(im)
            rows.append((lab, ims))
        nc = max(len(r[1]) for r in rows)
        cols = cols or (["reference"] + ["engine"] * (nc - 1))
        hh = rows[0][1][0].height
        sheet = Image.new("RGB", (nc * (w + 6) - 6, len(rows) * (hh + 4)), (255, 255, 255))
        dr = ImageDraw.Draw(sheet)
        for i, (lab, ims) in enumerate(rows):
            y = i * (hh + 4)
            for c, im in enumerate(ims):
                x0 = c * (w + 6)
                sheet.paste(im, (x0, y))
                dr.rectangle([x0, y, x0 + 170, y + 16], fill=(0, 0, 0))
                dr.text((x0 + 4, y + 3), f"{lab} {cols[c]}", fill=(255, 255, 255))
        sheet.save(out, quality=85)

if __name__ == "__main__":
    main()
