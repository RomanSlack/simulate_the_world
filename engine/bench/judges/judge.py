#!/usr/bin/env python3
"""stw realism judges: score renders against real photos (evaluation only).

Three families, each answering a different question (docs/research/06):
  fr    aligned full-reference distance, render vs a reference of the SAME view
        (offline path-traced reference, golden image). Never vs an unaligned photo.
  img   per-image realism of a render with respect to a reference photo set:
        image statistics z-distance, embedding kNN distance, no-reference IQA.
  set   distribution distance between a render set and a photo set
        (CMMD, KID, FD on DINOv2 / Inception / SigLIP embeddings, spectrum, histograms).

CLI (run GPU work through tools/gpu-lock --shared):
  judge.py score --ref DIR --test DIR [--metrics ...] [--out scores.jsonl]
  judge.py pair  --ref a.png --test b.png       # aligned full-reference metrics
All scores are "lower is more real / closer" except where the record says
higher_better. Every record is appended and flushed as it is produced.
"""
import argparse
import glob
import json
import os
import sys
import time

os.environ.setdefault("HF_HOME", "/data/stw/.cache/hf")
os.environ.setdefault("TORCH_HOME", "/data/stw/.cache/torch")
os.environ.setdefault("XDG_CACHE_HOME", "/data/stw/.cache")

import numpy as np  # noqa: E402
import torch  # noqa: E402
import torch.nn.functional as F  # noqa: E402
from PIL import Image  # noqa: E402

DEV = "cuda" if torch.cuda.is_available() else "cpu"
LUMA = np.array([0.2126, 0.7152, 0.0722], np.float32)


def load(path, size=(768, 512)):
    im = Image.open(path).convert("RGB")
    if size and im.size != size:
        im = im.resize(size, Image.LANCZOS)
    return np.asarray(im, np.float32) / 255.0


def to_t(imgs):
    """list of HxWx3 float [0,1] -> Bx3xHxW tensor on DEV."""
    return torch.from_numpy(np.stack(imgs)).permute(0, 3, 1, 2).contiguous().to(DEV)


# ------------------------------------------------------------------ image statistics
def radial_psd(y):
    """Radially averaged log power spectrum of a luminance image, 24 log bins."""
    h, w = y.shape
    win = np.outer(np.hanning(h), np.hanning(w))
    p = np.abs(np.fft.fftshift(np.fft.fft2((y - y.mean()) * win))) ** 2
    fy, fx = np.meshgrid(np.fft.fftshift(np.fft.fftfreq(h)), np.fft.fftshift(np.fft.fftfreq(w)), indexing="ij")
    f = np.hypot(fx, fy)
    edges = np.geomspace(4 / min(h, w), 0.5, 25)
    b = np.digitize(f.ravel(), edges) - 1
    ok = (b >= 0) & (b < 24)
    s = np.bincount(b[ok], p.ravel()[ok], 24) / np.maximum(np.bincount(b[ok], minlength=24), 1)
    fc = np.sqrt(edges[:-1] * edges[1:])
    return np.log10(fc), np.log10(s + 1e-12)


def stats_features(img):
    """Hand-made, interpretable statistics known to separate CG from photos."""
    y = img @ LUMA
    lf, lp = radial_psd(y)
    slope = np.polyfit(lf[4:20], lp[4:20], 1)[0]           # natural images: about -2
    hf_ratio = lp[20:].mean() - lp[8:14].mean()              # fine-detail energy
    gy, gx = np.gradient(y)
    g = np.hypot(gx, gy).ravel()
    lg = np.log10(g + 1e-4)
    kurt = ((g - g.mean()) ** 4).mean() / (g.var() ** 2 + 1e-12)  # heavy tails in photos
    mx, mn = img.max(-1), img.min(-1)
    sat = (mx - mn) / (mx + 1e-4)
    lum_q = np.quantile(y, [0.02, 0.25, 0.5, 0.75, 0.98])
    lap = np.abs(y[1:-1, 1:-1] * 4 - y[:-2, 1:-1] - y[2:, 1:-1] - y[1:-1, :-2] - y[1:-1, 2:])
    return np.array([slope, hf_ratio, np.log10(kurt), lg.mean(), lg.std(),
                     sat.mean(), np.quantile(sat, 0.95), *lum_q, np.log10(lap.mean() + 1e-6)], np.float32)


STATS_NAMES = ["psd_slope", "psd_hf", "grad_logkurt", "loggrad_mean", "loggrad_std",
               "sat_mean", "sat_p95", "lum_p02", "lum_p25", "lum_p50", "lum_p75", "lum_p98", "loglap"]


# ------------------------------------------------------------------ embeddings
class Embedder:
    """Lazily loaded frozen backbones. name -> (B,D) L2-normalised features."""

    def __init__(self):
        self.m = {}

    def _clip(self, arch, tag):
        import open_clip
        model, _, pre = open_clip.create_model_and_transforms(arch, pretrained=tag)
        model = model.eval().to(DEV)
        mean = torch.tensor(pre.transforms[-1].mean, device=DEV).view(1, 3, 1, 1)
        std = torch.tensor(pre.transforms[-1].std, device=DEV).view(1, 3, 1, 1)
        size = pre.transforms[0].size
        size = size if isinstance(size, int) else size[0]
        return lambda x: model.encode_image((F.interpolate(x, size=(size, size), mode="bicubic", antialias=True) - mean) / std)

    def get(self, name):
        if name in self.m:
            return self.m[name]
        if name == "clip":      # CMMD backbone (Jayasumana et al. 2024)
            fn = self._clip("ViT-L-14-336", "openai")
        elif name == "siglip":  # held-out backbone, different family and training data
            fn = self._clip("ViT-B-16-SigLIP", "webli")
        elif name == "dino":    # FD-DINOv2 backbone (Stein et al. 2023)
            import timm
            model = timm.create_model("vit_large_patch14_dinov2.lvd142m", pretrained=True, num_classes=0, dynamic_img_size=True).eval().to(DEV)
            mean = torch.tensor([0.485, 0.456, 0.406], device=DEV).view(1, 3, 1, 1)
            std = torch.tensor([0.229, 0.224, 0.225], device=DEV).view(1, 3, 1, 1)
            fn = lambda x: model((F.interpolate(x, size=(224, 336), mode="bicubic", antialias=True) - mean) / std)  # noqa: E731
        elif name == "inception":  # FID/KID backbone (torchvision weights, not the TF FID graph)
            import torchvision
            model = torchvision.models.inception_v3(weights="IMAGENET1K_V1", aux_logits=True).eval().to(DEV)
            model.fc = torch.nn.Identity()
            mean = torch.tensor([0.485, 0.456, 0.406], device=DEV).view(1, 3, 1, 1)
            std = torch.tensor([0.229, 0.224, 0.225], device=DEV).view(1, 3, 1, 1)
            fn = lambda x: model((F.interpolate(x, size=(299, 299), mode="bilinear", antialias=True) - mean) / std)  # noqa: E731
        else:
            raise ValueError(name)
        self.m[name] = fn
        return fn

    def __call__(self, name, imgs, bs=16, grad=False):
        fn = self.get(name)
        out = []
        for i in range(0, len(imgs), bs):
            x = imgs[i:i + bs] if torch.is_tensor(imgs) else to_t(imgs[i:i + bs])
            with torch.set_grad_enabled(grad), torch.autocast("cuda", dtype=torch.bfloat16, enabled=DEV == "cuda"):
                f = fn(x).float()
            out.append(f / f.norm(dim=-1, keepdim=True) if name != "inception" else f)
        return torch.cat(out)


# ------------------------------------------------------------------ set metrics
def mmd2_rbf(x, y, sigma=10.0, scale=1000.0):
    """CMMD (Jayasumana et al. 2024): unbiased MMD^2 with a Gaussian kernel on CLIP features."""
    g = 1 / (2 * sigma ** 2)
    kxx = torch.exp(-g * torch.cdist(x, x) ** 2)
    kyy = torch.exp(-g * torch.cdist(y, y) ** 2)
    kxy = torch.exp(-g * torch.cdist(x, y) ** 2)
    m, n = len(x), len(y)
    v = (kxx.sum() - kxx.diag().sum()) / (m * (m - 1)) + (kyy.sum() - kyy.diag().sum()) / (n * (n - 1)) - 2 * kxy.mean()
    return float(v * scale)


def kid(x, y):
    """Kernel Inception Distance (Binkowski et al. 2018), unbiased, cubic polynomial kernel."""
    d = x.shape[1]
    k = lambda a, b: (a @ b.T / d + 1) ** 3  # noqa: E731
    kxx, kyy, kxy = k(x, x), k(y, y), k(x, y)
    m, n = len(x), len(y)
    return float((kxx.sum() - kxx.diag().sum()) / (m * (m - 1)) + (kyy.sum() - kyy.diag().sum()) / (n * (n - 1)) - 2 * kxy.mean())


def frechet(x, y):
    """Frechet distance between Gaussian fits. Biased and unstable when N < D: report, never gate."""
    from scipy import linalg
    x, y = x.double().cpu().numpy(), y.double().cpu().numpy()
    mu1, mu2 = x.mean(0), y.mean(0)
    s1, s2 = np.cov(x, rowvar=False), np.cov(y, rowvar=False)
    cs = linalg.sqrtm(s1 @ s2)
    return float(((mu1 - mu2) ** 2).sum() + np.trace(s1 + s2 - 2 * np.real(cs)))


def knn_dist(test, ref, k=3, exclude_self=False):
    """Mean cosine distance from each test feature to its k nearest reference features."""
    d = 1 - test @ ref.T
    if exclude_self:
        d = d + torch.eye(len(test), device=d.device) * 9
    return d.topk(k, largest=False).values.mean(1)


# ------------------------------------------------------------------ no-reference IQA
NR = {  # pyiqa name -> higher_better
    "brisque": False, "niqe": False, "musiq": True, "clipiqa": True, "topiq_nr": True,
}
_nr = {}


def nr_score(name, imgs):
    import pyiqa
    if name not in _nr:
        _nr[name] = pyiqa.create_metric(name, device=torch.device(DEV))
    out = []
    for i in range(0, len(imgs), 8):
        with torch.no_grad():
            out.append(_nr[name](to_t(imgs[i:i + 8])).flatten().float().cpu())
    return torch.cat(out).numpy()


# ------------------------------------------------------------------ full reference
_fr = {}


def fr_scores(ref, test, names=("ssim", "ms_ssim", "lpips_alex", "lpips_vgg", "dists", "flip")):
    """Aligned pair metrics, all oriented lower = closer (1-SSIM, 1-MS-SSIM)."""
    import piq
    r, t = to_t([ref]), to_t([test])
    out = {}
    with torch.no_grad():
        if "ssim" in names:
            out["ssim"] = 1 - float(piq.ssim(t, r, data_range=1.0))
        if "ms_ssim" in names:
            out["ms_ssim"] = 1 - float(piq.multi_scale_ssim(t, r, data_range=1.0))
        for net in ("alex", "vgg"):
            if f"lpips_{net}" in names:
                if net not in _fr:
                    import lpips
                    _fr[net] = lpips.LPIPS(net=net, verbose=False).to(DEV)
                out[f"lpips_{net}"] = float(_fr[net](t * 2 - 1, r * 2 - 1))
        if "dists" in names:
            if "dists" not in _fr:
                _fr["dists"] = piq.DISTS().to(DEV)
            out["dists"] = float(_fr["dists"](t, r))
    if "flip" in names:
        import flip_evaluator
        _, mean, _ = flip_evaluator.evaluate(ref, test, "LDR", applyMagma=False)
        out["flip"] = float(mean)
    return out


# ------------------------------------------------------------------ scoring a render set
def score_sets(ref_imgs, test_imgs, emb, backbones=("clip", "dino", "siglip", "inception")):
    """Set and per-image realism of test_imgs relative to ref_imgs. Returns (set_scores, per_image)."""
    res, per = {}, {}
    rs = np.stack([stats_features(x) for x in ref_imgs])
    ts = np.stack([stats_features(x) for x in test_imgs])
    mu, sd = rs.mean(0), rs.std(0) + 1e-6
    z = (ts - mu) / sd
    per["stats_z"] = np.sqrt((z ** 2).mean(1))
    res["stats_z_mean"] = float(per["stats_z"].mean())
    for b in backbones:
        fr_, ft = emb(b, ref_imgs), emb(b, test_imgs)
        if b == "clip":
            res["cmmd_clip"] = mmd2_rbf(ft, fr_)
        if b == "inception":
            res["kid_inception"] = kid(ft, fr_) * 1000
            res["fid_inception"] = frechet(ft, fr_)
        else:
            res[f"kid_{b}"] = kid(ft, fr_) * 1000
            res[f"fd_{b}"] = frechet(ft, fr_)
            per[f"knn_{b}"] = knn_dist(ft, fr_).cpu().numpy()
    return res, per


def list_images(d):
    return sorted(p for p in glob.glob(os.path.join(d, "*")) if p.lower().endswith((".png", ".jpg", ".jpeg")))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("score", help="score a render set against a reference photo set")
    s.add_argument("--ref", required=True)
    s.add_argument("--test", required=True)
    s.add_argument("--nr", default="", help="comma list of no-reference IQA metrics to add (cost and weak realism signal, see research 06)")
    s.add_argument("--backbones", default="clip,dino,siglip,inception")
    s.add_argument("--out")
    p = sub.add_parser("pair", help="aligned full-reference metrics")
    p.add_argument("--ref", required=True)
    p.add_argument("--test", required=True)
    a = ap.parse_args()
    t0 = time.time()
    if a.cmd == "pair":
        rec = {"ref": a.ref, "test": a.test, **fr_scores(load(a.ref, None), load(a.test, None))}
    else:
        rp, tp = list_images(a.ref), list_images(a.test)
        if len(rp) < 8 or len(tp) < 8:
            sys.exit("need at least 8 images per side; set metrics below about 30 are noisy (research 06)")
        ref, test = [load(x) for x in rp], [load(x) for x in tp]
        res, per = score_sets(ref, test, Embedder(), tuple(a.backbones.split(",")))
        for n in filter(None, a.nr.split(",")):
            v = nr_score(n, test)
            per[n] = v
            res[n + "_mean"] = float(v.mean())
        rec = {"schema": "stw.realism/0", "ref": a.ref, "test": a.test, "n_ref": len(ref), "n_test": len(test),
               "lower_is_more_real": True, "set": res,
               "per_image": {os.path.basename(f): {k: float(v[i]) for k, v in per.items()} for i, f in enumerate(tp)}}
    rec["wall_s"] = round(time.time() - t0, 2)
    line = json.dumps(rec)
    if getattr(a, "out", None):
        with open(a.out, "a") as f:
            f.write(line + "\n")
            f.flush()
    print(json.dumps(rec.get("set", rec), indent=1))


if __name__ == "__main__":
    main()
