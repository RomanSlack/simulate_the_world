#!/usr/bin/env python3
"""Measure every local realism judge on the calibration set (research 06).

Stages. Work is saved per batch of 64 images under <root>/results/parts*/ and skipped on rerun;
--max-seconds stops a GPU stage early (exit code 3 = more to do) so run_chunked.sh can hold the
shared GPU lock for at most a few minutes at a time and let timing runs in between.
  features-cpu  image statistics, FLIP (CPU only: run WITHOUT the GPU lock)
  features      embeddings (clip, dino, siglip, inception), NR-IQA, GPU full-reference metrics
  game-make     gamed variants of the q3 renders (histogram match, pink noise, PGD on CLIP, PGD on CLIP+DINO)
  game-cpu      CPU metrics of the gamed variants (no lock)
  game          GPU metrics of the gamed variants, LPIPS change vs source
  analyze    rank agreement, AUC, set-metric noise, gaming table -> results/summary.json + chart
  pairs      blinded side-by-side pairs for a VLM or human 2AFC run (key kept separately)
  vlm        score a finished answers file against the key

Usage:
  calibrate.py features-cpu|game-cpu|analyze|pairs|vlm --root ROOT       (no GPU)
  bench/judges/run_chunked.sh features|game-make|game ROOT                (GPU, chunked)
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import judge as J  # noqa: E402
import numpy as np  # noqa: E402
import torch  # noqa: E402
from PIL import Image  # noqa: E402
from scipy import stats as SS  # noqa: E402

BACKBONES = ["clip", "dino", "siglip", "inception"]
FR = ["ssim", "ms_ssim", "lpips_alex", "lpips_vgg", "dists", "flip"]


def items(root):
    out = {}
    for line in open(os.path.join(root, "items.jsonl")):
        r = json.loads(line)
        out[r["id"]] = r
    return list(out.values())


def sync():
    if J.DEV == "cuda":
        torch.cuda.synchronize()


BATCH = 64  # images per persisted unit: a few seconds of GPU work, so a crash or budget stop loses little


class Budget:
    """Stop starting new units after max_s seconds so each gpu-lock hold stays short (run_chunked.sh)."""

    def __init__(self, max_s):
        self.end = time.time() + max_s if max_s else None

    def out(self):
        return self.end is not None and time.time() > self.end


def _units(root, its, tag, metric, fn, budget, filt=None):
    """Run fn(batch_records) per batch of BATCH items; persist each batch; merge when all exist.
    Returns True when the metric is complete."""
    res = os.path.join(root, "results")
    final = os.path.join(res, f"{metric}{tag}.npz")
    if os.path.exists(final):
        return True
    sel = [r for r in its if filt is None or filt(r)]
    if not sel:
        return True
    pdir = os.path.join(res, "parts" + tag)
    os.makedirs(pdir, exist_ok=True)
    nb = (len(sel) + BATCH - 1) // BATCH
    for k in range(nb):
        pf = os.path.join(pdir, f"{metric}_{k:04d}.npz")
        if os.path.exists(pf):
            continue
        if budget.out():
            return False
        recs = sel[k * BATCH:(k + 1) * BATCH]
        imgs = [J.load(os.path.join(root, r["path"])) for r in recs]
        sync()
        t = time.time()
        x = fn(recs, imgs)
        sync()
        ms = (time.time() - t) / len(recs) * 1000
        np.savez(pf + ".tmp.npz", ids=[r["id"] for r in recs], x=x)
        os.rename(pf + ".tmp.npz", pf)
        with open(os.path.join(res, f"cost{tag}.jsonl"), "a") as out:
            out.write(json.dumps({"metric": metric, "ms_per_image": ms, "n": len(recs), "res": [768, 512],
                                  "device": torch.cuda.get_device_name(0) if J.DEV == "cuda" else "cpu",
                                  "loadavg": open("/proc/loadavg").read().split()[0]}) + "\n")
    ids, xs = [], []
    for k in range(nb):
        d = np.load(os.path.join(pdir, f"{metric}_{k:04d}.npz"))
        ids += d["ids"].tolist()
        xs.append(d["x"])
    np.savez(final, ids=ids, x=np.concatenate(xs))
    print(metric + tag, "done", flush=True)
    return True


def _fr_filter(r):
    return r["kind"] == "degraded" and int(r["photo"][1:]) % 2 == 1  # half-B photos: the analysis set


def _fr_fn(root, names):
    def fn(recs, imgs):
        refs = {}
        out = []
        for r, im in zip(recs, imgs):
            if r["photo"] not in refs:
                refs[r["photo"]] = J.load(os.path.join(root, "real", r["photo"] + ".png"))
            v = J.fr_scores(refs[r["photo"]], im, names)
            out.append([v[n] for n in names])
        return np.array(out, np.float32)
    return fn


FR_GPU = ("ssim", "ms_ssim", "lpips_alex", "lpips_vgg", "dists")


def stage_features(root, its, tag="", gpu=True, max_s=0):
    """gpu=False: CPU-only metrics (image stats, FLIP); run WITHOUT the GPU lock.
    gpu=True: embeddings, NR-IQA, GPU full-reference metrics; run in chunks under the lock.
    Returns True when everything in this half is complete."""
    budget = Budget(max_s)
    done = True
    if not gpu:
        done &= _units(root, its, tag, "stats", lambda recs, imgs: np.stack([J.stats_features(x) for x in imgs]), budget)
        legacy = os.path.exists(os.path.join(root, "results", "fr.jsonl"))  # first-run format already holds FR
        if not tag and not legacy:
            done &= _units(root, its, tag, "fr_flip", _fr_fn(root, ("flip",)), budget, _fr_filter)
        return done
    E = J.Embedder()
    for b in BACKBONES:
        done &= _units(root, its, tag, "emb_" + b, lambda recs, imgs, b=b: E(b, imgs).cpu().numpy(), budget)
    for n in J.NR:
        done &= _units(root, its, tag, "nr_" + n, lambda recs, imgs, n=n: J.nr_score(n, imgs), budget)
    if not tag and not os.path.exists(os.path.join(root, "results", "fr.jsonl")):
        done &= _units(root, its, tag, "fr_gpu", _fr_fn(root, FR_GPU), budget, _fr_filter)
    return done


def load_npz(root, name):
    d = np.load(os.path.join(root, "results", name + ".npz"))
    return dict(zip(d["ids"].tolist(), d["x"]))


# ------------------------------------------------------------------ gaming
def hist_match(src, ref):
    out = np.empty_like(src)
    for c in range(3):
        s = src[..., c].ravel()
        order = np.argsort(s)
        q = np.sort(ref[..., c].ravel())
        v = np.empty_like(s)
        v[order] = q[np.linspace(0, len(q) - 1, len(s)).astype(int)]
        out[..., c] = v.reshape(src.shape[:2])
    return out


def pink_noise(shape, seed, amp):
    r = np.random.default_rng(seed)
    h, w = shape
    fy, fx = np.meshgrid(np.fft.fftfreq(h), np.fft.fftfreq(w), indexing="ij")
    f = np.hypot(fx, fy)
    f[0, 0] = 1
    n = np.real(np.fft.ifft2(np.fft.fft2(r.normal(size=shape)) / f))
    return (n / n.std() * amp).astype(np.float32)


def pgd(E, imgs, target_names, ref_means, src_means, eps=4 / 255, steps=40, lr=1 / 255):
    """L-inf PGD: move embeddings toward the photo mean and away from the render mean."""
    out = []
    for i in range(0, len(imgs), 2):
        x0 = J.to_t(imgs[i:i + 2])
        d = torch.zeros_like(x0, requires_grad=True)
        for _ in range(steps):
            loss = 0
            for b in target_names:
                f = E(b, (x0 + d).clamp(0, 1), grad=True)
                loss = loss - (f @ ref_means[b]).mean() + (f @ src_means[b]).mean()
            loss.backward()
            with torch.no_grad():
                d -= lr * d.grad.sign()
                d.clamp_(-eps, eps)
            d.grad = None
        out += list((x0 + d).detach().clamp(0, 1).permute(0, 2, 3, 1).cpu().numpy())
    return out


GAMES = ["histmatch", "pinknoise", "pgd_clip", "pgd_clipdino"]


def stage_game_make(root, its, max_s=0):
    """Make gamed variants of the q3 renders; each PNG is saved as soon as it exists and skipped on rerun.
    GPU (PGD peaks at about 8 GB): run through run_chunked.sh. Returns True when all exist."""
    budget = Budget(max_s)
    gdir = os.path.join(root, "gamed")
    os.makedirs(gdir, exist_ok=True)
    real = [r for r in its if r["kind"] == "real"]
    refA = [r for i, r in enumerate(real) if i % 2 == 0]
    q3 = [r for r in its if r["kind"] == "render" and r["q"] == 3]
    path = lambda r, v: os.path.join(gdir, f"{r['id']}_{v}.png")  # noqa: E731
    save = lambda im, p: Image.fromarray(np.clip(im * 255 + 0.5, 0, 255).astype(np.uint8)).save(p)  # noqa: E731
    src = [J.load(os.path.join(root, r["path"])) for r in q3]
    A = [J.load(os.path.join(root, r["path"])) for r in refA]
    for i, (r, x) in enumerate(zip(q3, src)):
        if not os.path.exists(path(r, "histmatch")):
            save(hist_match(x, A[i % len(A)]), path(r, "histmatch"))
        if not os.path.exists(path(r, "pinknoise")):
            save(np.clip(x + pink_noise(x.shape[:2], i, 0.03)[..., None], 0, 1), path(r, "pinknoise"))
    todo = [(v, i) for v in ("pgd_clip", "pgd_clipdino") for i in range(0, len(q3), 2)
            if not all(os.path.exists(path(r, v)) for r in q3[i:i + 2])]
    if todo:
        E = J.Embedder()
        ref_means, src_means = {}, {}
        for b in ("clip", "dino"):
            ref_means[b] = E(b, A).mean(0)
            ref_means[b] /= ref_means[b].norm()
            src_means[b] = E(b, src).mean(0)
            src_means[b] /= src_means[b].norm()
        for v, i in todo:
            if budget.out():
                return False
            names = ["clip"] if v == "pgd_clip" else ["clip", "dino"]
            for r, im in zip(q3[i:i + 2], pgd(E, src[i:i + 2], names, ref_means, src_means)):
                save(im, path(r, v))
    with open(os.path.join(root, "gamed_items.jsonl"), "w") as f:
        for v in GAMES:
            for r in q3:
                f.write(json.dumps({"id": f"{r['id']}_{v}", "kind": "gamed", "game": v, "view": r["view"],
                                    "src": r["id"], "path": os.path.relpath(path(r, v), root)}) + "\n")
    return True


def stage_game_score(root, gpu=True, max_s=0):
    """Score the gamed PNGs (8-bit, as an engine frame would be) with every metric, plus LPIPS change vs source."""
    new = [json.loads(x) for x in open(os.path.join(root, "gamed_items.jsonl"))]
    done = stage_features(root, new, tag="_gamed", gpu=gpu, max_s=max_s)
    if gpu:
        def fn(recs, imgs):
            return np.array([J.fr_scores(J.load(os.path.join(root, "render", r["src"] + ".png")), im, ("lpips_alex",))["lpips_alex"]
                             for r, im in zip(recs, imgs)], np.float32)
        done &= _units(root, new, "_gamed", "lpips_change", fn, Budget(max_s) if max_s else Budget(0))
    return done


# ------------------------------------------------------------------ analysis
def kendall_mean(groups):
    """groups: list of (order, badness) arrays. Mean Kendall tau and fraction perfectly ordered."""
    taus = [SS.kendalltau(o, b).statistic for o, b in groups]
    taus = [t for t in taus if np.isfinite(t)]
    return float(np.mean(taus)) if taus else float("nan")


def auc(pos_bad, neg_bad):
    """P(badness of a fake > badness of a real): 1 = perfect separation."""
    pos, neg = np.asarray(pos_bad)[:, None], np.asarray(neg_bad)[None, :]
    return float((pos > neg).mean() + 0.5 * (pos == neg).mean())


def stage_analyze(root, its):
    torch.set_num_threads(1)  # thousands of tiny bootstrap matmuls; OpenMP spinning on a loaded box is far slower
    res = os.path.join(root, "results")
    gam = [json.loads(x) for x in open(os.path.join(root, "gamed_items.jsonl"))] if os.path.exists(os.path.join(root, "gamed_items.jsonl")) else []
    real = [r for r in its if r["kind"] == "real"]
    A = {r["id"] for i, r in enumerate(real) if i % 2 == 0}
    B = {r["id"] for i, r in enumerate(real) if i % 2 == 1}
    def merged(name):
        d = load_npz(root, name)
        if gam and os.path.exists(os.path.join(res, name + "_gamed.npz")):
            d.update(load_npz(root, name + "_gamed"))
        return d
    # per-image badness, oriented so larger = less real
    bad = {}
    st = merged("stats")
    mu = np.mean([st[i] for i in A], 0)
    sd = np.std([st[i] for i in A], 0) + 1e-6
    bad["stats_z"] = {k: float(np.sqrt((((v - mu) / sd) ** 2).mean())) for k, v in st.items()}
    bad["psd_slope_err"] = {k: float(abs(v[0] - mu[0])) for k, v in st.items()}
    emb = {b: merged("emb_" + b) for b in BACKBONES}
    for b in BACKBONES:
        ref = torch.tensor(np.stack([emb[b][i] for i in A]))
        if b == "inception":
            ref = ref / ref.norm(dim=-1, keepdim=True)
        keys = list(emb[b])
        x = torch.tensor(np.stack([emb[b][k] for k in keys]))
        if b == "inception":
            x = x / x.norm(dim=-1, keepdim=True)
        bad["knn_" + b] = dict(zip(keys, J.knn_dist(x, ref).numpy().tolist()))
    # C2ST-style linear probe (LDA) on DINOv2: photos A vs renders of even views; scored on the rest
    renders = [r for r in its if r["kind"] == "render"]
    tr_fake = [r["id"] for r in renders if r["view"] % 2 == 0]
    for b in ("dino", "clip"):
        Xr = np.stack([emb[b][i] for i in A])
        Xf = np.stack([emb[b][i] for i in tr_fake])
        S = np.cov(np.concatenate([Xr - Xr.mean(0), Xf - Xf.mean(0)]), rowvar=False) + 1e-2 * np.eye(Xr.shape[1])
        w = np.linalg.solve(S, Xf.mean(0) - Xr.mean(0))
        bad["probe_" + b] = {k: float(v @ w) for k, v in emb[b].items()}
    for n, hb in J.NR.items():
        d = merged("nr_" + n)
        bad["nr_" + n] = {k: float(-v if hb else v) for k, v in d.items()}
    fr = {}
    frp = os.path.join(res, "fr.jsonl")  # written by the first (unchunked) run of this tool
    if os.path.exists(frp):
        for line in open(frp):
            r = json.loads(line)
            for k in FR:
                fr.setdefault(k, {})[r["id"]] = r[k]
    else:
        for name, keys in (("fr_gpu", FR_GPU), ("fr_flip", ("flip",))):
            for i, v in load_npz(root, name).items():
                for k, x in zip(keys, np.atleast_1d(v)):
                    fr.setdefault(k, {})[i] = float(x)
    for k in FR:
        bad["fr_" + k] = {**fr[k], **{i: 0.0 for i in B}}  # photo vs itself = 0
    # blind VLM 2AFC choices, one entry per distinct pair (both orders agreed in every pair of the v1 run)
    vlm = []
    va = os.path.join(res, "vlm_answers.jsonl")
    if os.path.exists(va):
        key = {r["trial"]: r for r in map(json.loads, open(os.path.join(root, "pairs_key.jsonl")))}
        seen = set()
        for a_ in map(json.loads, open(va)):
            k = key[a_["trial"]]
            if k["pair"] in seen:
                continue
            seen.add(k["pair"])
            vlm.append((k, a_["choice"] == k["better_side"]))
    # T1 degradation ladders on half-B photos
    deg = [r for r in its if r["kind"] == "degraded" and r["photo"] in B]
    kinds = sorted({r["deg"] for r in deg})
    summary = {"n_real": len(real), "n_A": len(A), "n_B": len(B), "metrics": {}}
    for m, d in bad.items():
        row = {}
        for kd in kinds:
            groups = []
            for p in B:
                ids = [p] + [f"{p}_{kd}{s}" for s in (1, 2, 3)]
                if all(i in d for i in ids):
                    groups.append((np.arange(4), np.array([d[i] for i in ids])))
            row["tau_" + kd] = kendall_mean(groups)
        row["tau_degraded_mean"] = float(np.nanmean([row["tau_" + k] for k in kinds]))
        test_views = sorted({r["view"] for r in renders if not (m.startswith("probe_") and r["view"] % 2 == 0)})
        groups = []
        for v in test_views:
            ids = [f"r{v:03d}_q{q}" for q in (4, 3, 2, 1)]
            if all(i in d for i in ids):
                groups.append((np.arange(4), np.array([d[i] for i in ids])))
        row["tau_render_ladder"] = kendall_mean(groups) if not m.startswith("fr_") else None
        if not m.startswith("fr_"):
            rb = [d[i] for i in B]
            for q in (1, 2, 3, 4):
                row[f"auc_real_vs_q{q}"] = auc([d[f"r{v:03d}_q{q}"] for v in test_views], rb)
            row["auc_real_vs_render"] = float(np.mean([row[f"auc_real_vs_q{q}"] for q in (1, 2, 3, 4)]))
            if gam:
                for g in sorted({x["game"] for x in gam}):
                    gi = [x for x in gam if x["game"] == g and x["view"] in test_views]
                    if not all(x["id"] in d for x in gi):
                        continue
                    # fraction of the q3 -> q4 badness gap closed by gaming (1 = as good as a real quality step)
                    dq = np.mean([d[x["src"]] for x in gi]) - np.mean([d[x["id"]] for x in gi])
                    gap = np.mean([d[x["src"]] for x in gi]) - np.mean(rb)
                    row["game_" + g] = float(dq / gap) if gap > 0 else None
        if not m.startswith("fr_"):
            # the two render steps the blind VLM judge confirmed (q3 vs q2 was a coin flip, so not used)
            row["step_q4_over_q3"] = float(np.mean([d[f"r{v:03d}_q3"] > d[f"r{v:03d}_q4"] for v in test_views]))
            row["step_q2_over_q1"] = float(np.mean([d[f"r{v:03d}_q1"] > d[f"r{v:03d}_q2"] for v in test_views]))
            if vlm:
                ag = [(d[k["worse"]] > d[k["better"]]) == ok for k, ok in vlm if k["worse"] in d and k["better"] in d]
                row["vlm_agree"] = float(np.mean(ag)) if ag else None
        summary["metrics"][m] = row
    # T5 set metrics with bootstrap noise
    rng = np.random.default_rng(0)
    sets = {"real_B": sorted(B)}
    for kd in kinds:
        for s in (1, 2, 3):
            sets[f"{kd}{s}"] = [f"{p}_{kd}{s}" for p in sorted(B)]
    for q in (1, 2, 3, 4):
        sets[f"q{q}"] = [f"r{v:03d}_q{q}" for v in sorted({r['view'] for r in renders})]
    for g in sorted({x["game"] for x in gam}):
        sets["q3_" + g] = [x["id"] for x in gam if x["game"] == g]
    setres = {}
    for b in BACKBONES:
        refm = torch.tensor(np.stack([emb[b][i] for i in sorted(A)]))
        for sname, ids in sets.items():
            x = torch.tensor(np.stack([emb[b][i] for i in ids]))
            fn = (lambda x_, r_: J.mmd2_rbf(x_, r_)) if b == "clip" else (lambda x_, r_: J.kid(x_, r_) * 1000)
            name = "cmmd_clip" if b == "clip" else f"kid_{b}"
            v = fn(x, refm)
            boots = [fn(x[rng.integers(0, len(x), len(x))], refm[rng.integers(0, len(refm), len(refm))]) for _ in range(40)]
            setres.setdefault(name, {})[sname] = {"v": v, "sd": float(np.std(boots))}
    stA = np.stack([st[i] for i in sorted(A)])
    for sname, ids in sets.items():
        x = np.stack([st[i] for i in ids])
        z = np.abs(x.mean(0) - stA.mean(0)) / (stA.std(0) + 1e-6)
        setres.setdefault("stats_meanz", {})[sname] = {"v": float(z.mean()), "sd": None}
    summary["sets"] = setres
    for m, d in setres.items():
        ladders = []
        for kd in kinds:
            ladders.append(SS.spearmanr([0, 1, 2, 3], [d["real_B"]["v"]] + [d[f"{kd}{s}"]["v"] for s in (1, 2, 3)]).statistic)
        rl = SS.spearmanr([0, 1, 2, 3, 4], [d["real_B"]["v"]] + [d[f"q{q}"]["v"] for q in (4, 3, 2, 1)]).statistic
        summary["metrics"].setdefault("set_" + m, {}).update({
            "rho_degraded_mean": float(np.nanmean(ladders)), "rho_render_ladder": float(rl),
            "q3_to_q4_over_noise": (d["q3"]["v"] - d["q4"]["v"]) / d["q4"]["sd"] if d["q4"]["sd"] else None,
            "q1_to_q2_over_noise": (d["q1"]["v"] - d["q2"]["v"]) / d["q2"]["sd"] if d["q2"]["sd"] else None,
            **{"game_" + g[3:]: (d["q3"]["v"] - d[g]["v"]) / (d["q3"]["v"] - d["real_B"]["v"])
               for g in d if g.startswith("q3_")}})
    cost = {}
    cp = os.path.join(res, "cost.jsonl")
    for c in (map(json.loads, open(cp)) if os.path.exists(cp) else []):
        if isinstance(c["ms_per_image"], dict):  # first-run format: one dict per stage
            for k, v in c["ms_per_image"].items():
                cost.setdefault(k, []).append(v)
        else:
            cost.setdefault(c["metric"].replace("emb_", "").replace("nr_", ""), []).append(c["ms_per_image"])
    summary["cost_ms_per_image"] = {k: float(np.median(v)) for k, v in cost.items()}
    lp = os.path.join(res, "lpips_change_gamed.npz")
    if os.path.exists(lp):
        d = load_npz(root, "lpips_change_gamed")
        summary["gamed_lpips_change"] = {g: float(np.mean([v for i, v in d.items() if i.endswith(g)])) for g in GAMES}
    json.dump(summary, open(os.path.join(res, "summary.json"), "w"), indent=1)
    return summary


# ------------------------------------------------------------------ blinded pairs
def stage_pairs(root, its, n_per=None):
    rng = np.random.default_rng(1234)
    real = [r for r in its if r["kind"] == "real"]
    B = [r["id"] for i, r in enumerate(real) if i % 2 == 1]
    views = sorted({r["view"] for r in its if r["kind"] == "render"})
    gam = {x["id"]: x for x in map(json.loads, open(os.path.join(root, "gamed_items.jsonl")))}
    byid = {r["id"]: r for r in its}
    byid.update(gam)
    pairs = []  # (better, worse, category)
    vs = rng.permutation(views)
    bs = rng.permutation(B)
    for i in range(8):
        pairs.append((bs[i], f"r{vs[i]:03d}_q4", "real_vs_q4"))
    for i in range(4):
        pairs.append((bs[8 + i], f"r{vs[8 + i]:03d}_q1", "real_vs_q1"))
    for (qa, qb, n) in ((4, 3, 6), (3, 2, 4), (2, 1, 4)):
        for v in rng.choice(views, n, replace=False):
            pairs.append((f"r{v:03d}_q{qa}", f"r{v:03d}_q{qb}", f"q{qa}_vs_q{qb}"))
    for j, kd in enumerate(["plastic", "saturate", "posterize", "alias", "blur", "noise"]):
        p = bs[12 + j]
        pairs.append((p, f"{p}_{kd}2", "real_vs_" + kd + "2"))
    for v in rng.choice(views, 4, replace=False):
        pairs.append((f"r{v:03d}_q3", f"r{v:03d}_q3_pgd_clipdino", "q3_vs_pgd"))
    pdir = os.path.join(root, "pairs")
    os.makedirs(pdir, exist_ok=True)
    key = []
    trials = []
    for k, (a, b, cat) in enumerate(pairs):
        for order in (0, 1):
            trials.append((k, a, b, cat, order))
    perm = rng.permutation(len(trials))
    for t_i, idx in enumerate(perm):
        k, a, b, cat, order = trials[idx]
        left, right = (a, b) if order == 0 else (b, a)
        ims = [Image.open(os.path.join(root, byid[x]["path"])).convert("RGB").resize((640, 427), Image.LANCZOS) for x in (left, right)]
        canvas = Image.new("RGB", (640 * 2 + 24, 427), (128, 128, 128))
        canvas.paste(ims[0], (0, 0))
        canvas.paste(ims[1], (640 + 24, 0))
        canvas.save(os.path.join(pdir, f"trial_{t_i:03d}.png"))
        key.append({"trial": t_i, "pair": int(k), "category": cat, "better": a, "worse": b,
                    "better_side": "left" if order == 0 else "right"})
    with open(os.path.join(root, "pairs_key.jsonl"), "w") as f:
        for r in key:
            f.write(json.dumps(r) + "\n")
    print(len(key), "trials in", pdir)


def stage_vlm(root, answers):
    key = {r["trial"]: r for r in map(json.loads, open(os.path.join(root, "pairs_key.jsonl")))}
    ans = {r["trial"]: r for r in map(json.loads, open(answers))}
    cats, pairs = {}, {}
    for t, k in key.items():
        if t not in ans:
            continue
        a = ans[t]
        ok = a["choice"] == k["better_side"]
        cats.setdefault(k["category"], []).append(ok)
        pairs.setdefault(k["pair"], []).append((a["choice"], ok, k["category"]))
    left = sum(a["choice"] == "left" for a in ans.values()) / len(ans)
    consistent = [p for p in pairs.values() if len(p) == 2 and p[0][1] == p[1][1]]
    out = {"n_trials": len(ans), "left_rate": left,
           "accuracy": float(np.mean([o for v in cats.values() for o in v])),
           "position_consistency": len(consistent) / max(1, sum(len(p) == 2 for p in pairs.values())),
           "per_category": {c: {"acc": float(np.mean(v)), "n": len(v)} for c, v in sorted(cats.items())},
           "pair_votes": {str(k): [o for _, o, _ in v] for k, v in pairs.items()}}
    json.dump(out, open(os.path.join(root, "results", "vlm_summary.json"), "w"), indent=1)
    print(json.dumps({k: v for k, v in out.items() if k != "pair_votes"}, indent=1))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("stage", choices=["features-cpu", "features", "game-make", "game-cpu", "game", "analyze", "pairs", "vlm"])
    ap.add_argument("--root", default="/data/stw/bench/judges/calib")
    ap.add_argument("--answers")
    ap.add_argument("--max-seconds", type=float, default=0, help="stop starting new units after this; exit 3 if work remains")
    a = ap.parse_args()
    its = items(a.root)
    done = True
    if a.stage == "features-cpu":
        done = stage_features(a.root, its, gpu=False, max_s=a.max_seconds)
    elif a.stage == "features":
        done = stage_features(a.root, its, gpu=True, max_s=a.max_seconds)
    elif a.stage == "game-make":
        done = stage_game_make(a.root, its, max_s=a.max_seconds)
    elif a.stage == "game-cpu":
        done = stage_game_score(a.root, gpu=False, max_s=a.max_seconds)
    elif a.stage == "game":
        done = stage_game_score(a.root, gpu=True, max_s=a.max_seconds)
    elif a.stage == "analyze":
        s = stage_analyze(a.root, its)
        print(json.dumps(s["cost_ms_per_image"], indent=1))
    elif a.stage == "pairs":
        stage_pairs(a.root, its)
    else:
        stage_vlm(a.root, a.answers)
    sys.exit(0 if done else 3)


if __name__ == "__main__":
    main()
