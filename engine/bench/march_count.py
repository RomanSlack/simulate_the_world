#!/usr/bin/env python3
"""Who marches which pixel: python3 bench/march_count.py DIR/shot-00000 (made by bench/march_count.sh).
Reads the count-mode outputs of the conifer stand, shrubs.surface and the steppe in
materials.detail (rgb: cells looked at on view rays, on sun rays, bits; a: the pass's own weight),
grass.surface and trees_broadleaf.surface. The grass canopy has no march: its share is listed alone."""
import json, sys
import numpy as np

stem = sys.argv[1]
v = json.load(open(stem + ".view.json"))
w, h = v["w"], v["h"]
tex = lambda n: np.fromfile(f"{stem}.{n}.raw", np.float16).astype(np.float32).reshape(h, w, 4)
stand, shrub, steppe, grass, tree = (tex(n) for n in ("trees_conifer.stand", "shrubs.surface", "materials.albedo", "grass.surface", "trees_broadleaf.surface"))
land = np.fromfile(stem + ".depth.f32", np.float32).reshape(h, w) > 0
N = w * h
pc = lambda m, of=N: 100.0 * float(np.sum(m)) / max(float(np.sum(of)) if not np.isscalar(of) else of, 1.0)
P = {"stand": stand, "shrubs": shrub, "steppe": steppe}
bits = {k: np.where(land, a[..., 2], 0).astype(np.int32) for k, a in P.items()}
view = {k: np.where(land, a[..., 0], 0) for k, a in P.items()}
sun = {k: np.where(land, a[..., 1], 0) for k, a in P.items()}
march = {k: (b & 5) > 0 for k, b in bits.items()}
full = {k: (b & 16) > 0 for k, b in bits.items()}
hit = {k: (b & 2) > 0 for k, b in bits.items()}

# What the resolve does with each pass (apps/stw/shaders/app.slang resolve_fs), front to back.
blade = np.clip(grass[..., 0], 0, 1)
near = ((tree[..., 3] >= 1) & (blade < 0.5)) | (blade >= 1) # a near tree or a blade is the whole pixel
A = stand[..., 3]
mapped_tree = A < -3.5
cover_stand = np.where(mapped_tree, 1, np.where(A > 0, np.clip(A, 0, 1), np.where(A < -1, np.clip(-1 - A, 0, 1), 0)))
sa = shrub[..., 3]
own = np.clip(sa - 1, 0, 1)
w_shrub = np.clip(sa, 0, 1)
# share of each pass's result that is left in the picture (local fade within 36 m left out: upper bound)
keep = {
    "stand": np.where(near, 0, np.where(A > 0, cover_stand * (1 - own), cover_stand)),
    "shrubs": np.where(near | mapped_tree, 0, w_shrub * np.where(A > 0, 1 - np.clip(A, 0, 1) * (1 - own), 1)),
}
keep["steppe"] = np.where(near | mapped_tree, 0, np.clip(steppe[..., 3], 0, 1))
print(f"{stem}  {w}x{h}  land {pc(land):.1f}% of the screen; grass canopy (no march) {pc(land & (grass[..., 3] > 0)):.1f}%; near tree or blade owns {pc(land & near):.1f}%")
print("pass    full%  march%  view%  view hit%  cells/marched px (view, sun)  total Mcells  in view rays that hit nothing  where its result is not shown")
total = sum(float((view[k] + sun[k]).sum()) for k in P)
for k in P:
    m, c = march[k], view[k] + sun[k]
    vw = (bits[k] & 1) > 0
    n = max(m.sum(), 1)
    t = max(float(c.sum()), 1.0)
    print(f"{k:7s} {pc(full[k]):5.1f}  {pc(m):6.1f}  {pc(vw):5.1f}  {pc(hit[k], vw):9.1f}  {view[k].sum() / n:9.1f} {sun[k].sum() / n:9.1f}  {t / 1e6:18.1f}  {100 * float(view[k][vw & ~hit[k]].sum()) / t:20.1f}%  {100 * float(c[keep[k] <= 0].sum()) / t:20.1f}%  ({pc(m & (keep[k] <= 0), m):.1f}% of its marched px)")
c3 = sum(march[k].astype(int) for k in P)
f3 = sum(full[k].astype(int) for k in P)
print(f"marched by any {pc(c3 > 0):.1f}% of the screen; by two or more {pc(c3 > 1, c3 > 0):.1f}% of those, by all three {pc(c3 > 2, c3 > 0):.1f}%")
print(f"full work by any {pc(f3 > 0):.1f}%; by two or more {pc(f3 > 1, f3 > 0):.1f}% of those")
for a, b in (("stand", "shrubs"), ("stand", "steppe"), ("shrubs", "steppe")):
    print(f"  {a} and {b}: marched both {pc(march[a] & march[b], c3 > 0):.1f}% of marched px, full both {pc(full[a] & full[b], f3 > 0):.1f}%")
lost = sum(float((view[k] + sun[k])[keep[k] <= 0].sum()) for k in P)
over = sum(float((view[k] + sun[k])[(c3 > 1) & (keep[k] <= 0)].sum()) for k in P)
miss = sum(float(view[k][((bits[k] & 1) > 0) & ~hit[k]].sum()) for k in P)
print(f"cells {total / 1e6:.1f} M: on view rays that hit nothing {100 * miss / total:.1f}%, in results not shown {100 * lost / total:.1f}% (of which where another pass marches too {100 * over / total:.1f}%)")
# what a perfect order (tree, then shrub, then steppe) could save in shrubs and steppe
for front, back in ((mapped_tree, "shrubs"), (mapped_tree, "steppe"), (hit["shrubs"] & (w_shrub >= 0.99), "steppe"), (near, "stand"), (near, "shrubs"), (near, "steppe")):
    nm = "mapped tree" if front is mapped_tree else "near tree/blade" if front is near else "solid shrub"
    c = view[back] + sun[back]
    print(f"  {back} behind a {nm}: {pc(front & full[back], full[back]):.1f}% of its full px, {100 * float(c[front].sum()) / max(float(c.sum()), 1):.1f}% of its cells")
# After the skips other lanes already have on the way: near trees and full blades hide all three
# (cost-stand 594d815e, cost-steppe efc79a56, shrubs only by a full blade), a mapped tree hides
# shrubs (cost-shrubs-surface 519ef9ba). What a link from the stand and shrubs to the steppe adds.
cells = {k: view[k] + sun[k] for k in P}
gone = {"stand": near, "shrubs": (blade >= 1) | (mapped_tree & (blade <= 0)), "steppe": near}
left = {k: march[k] & ~gone[k] for k in P}
l3 = sum(m.astype(int) for m in left.values())
rest = sum(float(cells[k][left[k]].sum()) for k in P)
print(f"after the skips on the way: {100 * rest / total:.1f}% of the cells left; marched by two or more {pc(l3 > 1, l3 > 0):.1f}% of the pixels still marched")
for name, k, m in (("shrubs behind a near tree", "shrubs", near), ("steppe behind a mapped tree", "steppe", mapped_tree & (blade <= 0)), ("steppe where shrubs cover all", "steppe", (w_shrub >= 0.999) & ~mapped_tree)):
    print(f"  still to win, {name}: {100 * float(cells[k][left[k] & m].sum()) / total:.2f}% of all cells, {pc(left[k] & m):.2f}% of the screen")
