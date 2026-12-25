"""Move geology's 2.4 m bare-rock masks onto regenerated cliffs (wasatch_rock.py).

The masks rank the 16 x 16 sub-cells of each level-18 cell by how bare they are: measured bare
share where lidar saw it, a fitted score elsewhere (geology-0006). On new ground the same ranking
draws soil across new walls. Each sub-cell's score therefore moves by the change of slope +
convexity between the survey pages and the new ones, and the cell is ranked again. The cell's rock
share, lithology, cover and end members stay exactly as measured.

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
    b = path.read_bytes()
    magic, level, n, words, step = struct.unpack("<8sIIIf", b[:24])
    if (magic, level, words, step) != (b"STWRMK02", LEVEL, br.MASK_WORDS, br.MARGIN_STEP):
        raise ValueError(f"Unexpected masks in {path}")
    head = np.frombuffer(b, "<u4", 4 * n, 24).reshape(n, 4)
    at = np.concatenate([[0], np.cumsum(head[:, 3])])
    return {tuple(h[:3].tolist()): (int(a), int(h[3])) for h, a in zip(head, at)}, \
        np.frombuffer(b, "<u4", offset=24 + 16 * n).reshape(-1, words).copy(), 24 + 16 * n


def read_cells(path):
    b = path.read_bytes()
    _, level, n, side = struct.unpack("<8sIII", b[:20])
    keys = np.frombuffer(b, "<u4", 3 * n, 20).reshape(n, 3)
    v = np.frombuffer(b, np.uint8, offset=20 + 12 * n).reshape(n, side, side, 4)
    return {tuple(k): v[q] for q, k in enumerate(keys.tolist())}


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
    where, words, head = read_masks(field / "M18.masks")
    cells = read_cells(field / "R18.pages")
    ids, scores = [], []
    for name in index["study"]["window"]:
        x, y, n = WINDOWS[name]
        i, j, n = (x - n // 2) * 4, (y - n // 2) * 4, n * 4
        old = oj.read_patch(survey / "L23.pages", 23, i, j, n)
        now = oj.read_patch(new / row["file"], 23, i, j, n, new / row["overlay"])
        c = P // R
        moved = np.abs(now - old)[:, :, 2:-2, 2:-2].reshape(n, n, c, R, c, R).max((3, 5)).transpose(0, 2, 1, 3).reshape(n * c, n * c)
        dq = page_score(now, i, j) - page_score(old, i, j)
        for b, a in np.argwhere(moved > 0.25):
            ci, cj = i * c + a, j * c + b
            key = (bp.FACE, int(ci // P), int(cj // P))
            if key not in cells:
                continue
            v = cells[key][cj % P, ci % P]
            m = int(v[1]) | int(v[2]) << 8
            if m != 0xFFFF:
                ids.append(where[key][0] + m)
                scores.append(dq[b, a])
        print(name, len(ids), "cells ranked again", flush=True)
    ids = np.array(ids)
    fresh, changed = rerank(br.decode_margins(words[ids]), np.array(scores))
    print("share of sub-cells that changed class %.3f" % changed, flush=True)
    words[ids] = np.concatenate([fresh, br.edge_offsets(fresh).view(np.uint32)[:, None]], 1)
    out.mkdir(parents=True, exist_ok=False)
    for f in field.iterdir():
        if f.suffix in (".pages", ".cover"):
            shutil.copyfile(f, out / f.name)
    (out / "M18.masks").write_bytes((field / "M18.masks").read_bytes()[:head] + words.astype("<u4").tobytes())
    meta = json.loads((field / "index.json").read_text())
    meta["masks_moved"] = dict(cells=len(ids), field=field.name, terrain=index["study"],
                               sha256=hashlib.sha256((out / "M18.masks").read_bytes()).hexdigest())
    (out / "index.json").write_text(json.dumps(meta, indent=1) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for a in ("survey", "new", "field", "out"):
        p.add_argument(a, type=Path)
    o = p.parse_args()
    rebuild(o.survey, o.new, o.field, o.out)
