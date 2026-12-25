"""Fit geology's bare-rock field to regenerated cliffs (wasatch_rock.py).

The masks rank the 16 x 16 sub-cells of each level-18 cell by how bare they are: measured bare
share where lidar saw it, a fitted score elsewhere (geology-0006). On new ground the same ranking
draws soil across new walls. Each sub-cell's score therefore moves by the change of slope +
convexity between the survey pages and the new ones, and the cell is ranked again. The cell's rock
share, lithology, cover and end members stay as measured. Only under the new talus fans
(talus.npz) does the share grow: loose rock over FAN_M deep is bare rock.

Usage: wasatch_rock_field.py SURVEY_PAGES NEW_PAGES ROCK_FIELD OUT
"""
import argparse
import hashlib
import json
import shutil
import struct
import sys
from pathlib import Path

import numpy as np

import build_pages as bp
import olympus_joints as oj
from wasatch_rock import WINDOWS

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "geology/tools"))
import build_rock as br  # noqa: E402

P, LEVEL, SUB = bp.PAGE, 18, 16  # field level, sub-cells per cell edge (level 22)
R = 1 << (23 - LEVEL)
NONE = 0xFFFF
FAN_M = 0.6


def page_score(pages, i, j):
    """build_rock's slope + convexity (degrees) at 16 x 16 per field cell, for L23 pages at (i, j)."""
    n = len(pages)
    c = P // R
    out = np.empty((n * c, n * c, SUB, SUB), np.float32)
    for y in range(n):
        for x in range(n):
            dx, dy = br.cell_metres(23, bp.FACE, (i + x) * P + 32, (j + y) * P + 32)
            out[y * c:(y + 1) * c, x * c:(x + 1) * c] = br.sub_q16(br.page_q(pages[y, x], dx, dy), R, c)
    return out


def read_masks(path):
    """Per page (face, pi, pj): its masks, [count][words]."""
    b = path.read_bytes()
    magic, level, n, words, step = struct.unpack("<8sIIIf", b[:24])
    if (magic, level, words, step) != (b"STWRMK02", LEVEL, br.MASK_WORDS, br.MARGIN_STEP):
        raise ValueError(f"Unexpected masks in {path}")
    head = np.frombuffer(b, "<u4", 4 * n, 24).reshape(n, 4)
    all_words = np.frombuffer(b, "<u4", offset=24 + 16 * n).reshape(-1, words)
    parts = np.split(all_words, np.cumsum(head[:, 3])[:-1])
    return {tuple(h[:3].tolist()): list(p) for h, p in zip(head, parts)}


def read_cells(path):
    b = path.read_bytes()
    n, side = struct.unpack("<II", b[12:20])
    keys = np.frombuffer(b, "<u4", 3 * n, 20).reshape(n, 3)
    v = np.frombuffer(b, np.uint8, offset=20 + 12 * n).reshape(n, side, side, 4).copy()
    return {tuple(k): v[q] for q, k in enumerate(keys.tolist())}, b[:20 + 12 * n]


def rerank(before, change):
    """New margin words after the score moved by `change`, with each cell's rock count kept."""
    # Margins are stored in steps of 2 degrees: a fixed order decides between equal scores.
    score = (before + change).reshape(-1, 256) + (np.arange(256) * 97 % 256) * 1e-4
    rock = (before > 0).reshape(-1, 256)
    count = rock.sum(1)
    order = -np.sort(-score, 1)
    k = np.arange(len(score))
    score -= 0.5 * (order[k, count - 1] + order[k, count])[:, None]
    fresh = np.array([br.encode_margin(s) for s in score], np.uint32)
    after = br.decode_margins(fresh).reshape(-1, 256) > 0
    if (after.sum(1) != count).any():
        raise ValueError("A cell lost or gained rock")
    return fresh, (after != rock).mean()


def rebuild(survey, new, field, out):
    index = json.loads((new / "index.json").read_text())
    row = next(r for r in index["levels"] if r["level"] == 23)
    masks = read_masks(field / "M18.masks")
    cells, head = read_cells(field / "R18.pages")
    fans = np.load(new / "talus.npz") if (new / "talus.npz").exists() else {}
    c = P // R
    where, old_words, scores = [], [], []
    loose_at = {}
    for name in index["study"]["window"]:
        x, y, n = WINDOWS[name]
        i, j, n = (x - n // 2) * 4, (y - n // 2) * 4, n * 4
        old = oj.read_patch(survey / "L23.pages", 23, i, j, n)
        now = oj.read_patch(new / row["file"], 23, i, j, n, new / row["overlay"])
        moved = np.abs(now - old)[:, :, 2:-2, 2:-2].reshape(n, n, c, R, c, R).max((3, 5)).transpose(0, 2, 1, 3).reshape(n * c, n * c)
        dq = page_score(now, i, j) - page_score(old, i, j)
        if name in fans:
            deep = np.repeat(np.repeat(fans[name] > FAN_M, 2, 0), 2, 1).reshape(n * c, SUB, n * c, SUB).transpose(0, 2, 1, 3)
        for b, a in np.argwhere(moved > 0.25):
            ci, cj = int(i * c + a), int(j * c + b)
            key = (bp.FACE, ci // P, cj // P)
            if key not in cells:
                continue
            v = cells[key][cj % P, ci % P]
            m = int(v[1]) | int(v[2]) << 8
            if name in fans and deep[b, a].any():
                loose_at[key, cj % P, ci % P] = deep[b, a]
            if m != NONE:
                where.append((key, m))
                old_words.append(masks[key][m])
                scores.append(dq[b, a])
        print(name, len(where), "cells ranked again,", len(loose_at), "with talus", flush=True)
    fresh, changed = rerank(br.decode_margins(np.array(old_words)), np.array(scores))
    print("share of sub-cells that changed class %.3f" % changed, flush=True)
    touched = {}
    for (key, m), w in zip(where, fresh):
        touched[key, m] = w
    # Loose rock is bare. A cell without a mask gets one; its lithology is the nearest wall's.
    parents = set()
    for (key, b, a), deep in loose_at.items():
        v = cells[key][b, a]
        m = int(v[1]) | int(v[2]) << 8
        if m == NONE:
            margin = np.full((SUB, SUB), 9.0 if v[0] > 127 else -9.0)
        else:
            margin = br.decode_margins(np.array([touched.get((key, m), masks[key][m])], np.uint32))[0].astype(float)
        margin[deep] = np.maximum(margin[deep], 9.0)
        count = int((margin > 0).sum())
        lith = int(v[3]) & 15
        if lith < 2:
            page = cells[key][..., 3] & 15
            near = page[max(b - 12, 0):b + 13, max(a - 12, 0):a + 13]
            near = near[near >= 2]
            if near.size == 0:
                continue
            lith = int(np.bincount(near).argmax())
        if count == 256:
            margin[0, 0] = -1.0
            count = 255
        if m == NONE:
            m = len(masks.setdefault(key, []))
            masks[key].append(None)
        touched[key, m] = br.encode_margin(margin.reshape(256))
        v[:] = round(count / 256 * 255), m & 255, m >> 8, (int(v[3]) & 0xF0) | lith
        parents.add((key[1] * P + a, key[2] * P + b))
    at = sorted(touched)
    w = np.array([touched[k] for k in at], np.uint32)
    w = np.concatenate([w, br.edge_offsets(w).view(np.uint32)[:, None]], 1)
    for (key, m), words in zip(at, w):
        masks[key][m] = words

    out.mkdir(parents=True, exist_ok=False)
    meta = json.loads((field / "index.json").read_text())
    shutil.copyfile(field / "C.cover", out / "C.cover")
    br.OUT = out
    meta["masks"] |= br.write_masks(LEVEL, masks)
    child = cells
    (out / "R18.pages").write_bytes(head + b"".join(child[k].tobytes() for k in child))
    for level in range(LEVEL - 1, 11, -1):  # coarser cells stay the mean of their children
        coarse, head = read_cells(field / f"R{level}.pages")
        up = set()
        for ci, cj in sorted({(ci // 2, cj // 2) for ci, cj in parents}):
            key = (bp.FACE, ci // P, cj // P)
            if key not in coarse:
                continue
            f = [child[bp.FACE, x // P, y // P][y % P, x % P, 0] if (bp.FACE, x // P, y // P) in child else 0
                 for x in (2 * ci, 2 * ci + 1) for y in (2 * cj, 2 * cj + 1)]
            v = coarse[key][cj % P, ci % P]
            v[0] = round(float(np.mean(f)))
            up.add((ci, cj))
        (out / f"R{level}.pages").write_bytes(head + b"".join(coarse[k].tobytes() for k in coarse))
        child, parents = coarse, up
    meta["fitted_to"] = dict(cells=len(where), talus_cells=len(loose_at), field=field.name, terrain=index["study"],
                             sha256={f.name: hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(out.iterdir())})
    (out / "index.json").write_text(json.dumps(meta, indent=1) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("survey", "new", "field", "out"):
        p.add_argument(a, type=Path)
    o = p.parse_args()
    rebuild(o.survey, o.new, o.field, o.out)
