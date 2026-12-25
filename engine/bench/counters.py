#!/usr/bin/env python3
"""Prints STW_COUNTERS tables: python3 bench/counters.py A.json [B.json] [--top N]
One file: the passes with the most work. Two files: B against A, passes that differ.
p50 over the last frames; a pass that does not run every frame shows its mean with a ~. - is "not known"."""
import json, sys

COLS = [("vertex_invocations", "vertex"), ("clip_triangles_in", "tri in"), ("clip_triangles_out", "tri out"),
        ("fragment_invocations", "fragment"), ("compute_invocations", "compute"), ("draws", "draws"),
        ("dispatches", "disp"), ("upload_bytes", "upload B"), ("copy_bytes", "copy B"), ("attachment_bytes", "attach B")]


def val(r, k):
    v = r.get(k)
    return None if v is None else v["p50"] if v["p50"] or not v["max"] else v["mean"]


def num(v):
    for d, u in ((1e9, "G"), (1e6, "M"), (1e4, "k")):
        if abs(v) >= d:
            return f"{v / (1e3 if u == 'k' else d):.2f}{u}"
    return f"{v:.0f}"


def cell(r, k):
    v = val(r, k)
    return "-" if v is None else ("~" if v and not r[k]["p50"] else "") + num(v)


def over(r):
    f, p = val(r, "fragment_invocations"), val(r, "target_pixels")
    return f"{f / p:.2f}" if f and p else ""


def ms(r):
    return "-" if r["gpu_ms_p50"] is None else f"{r['gpu_ms_p50']:.3f}"


args = sys.argv[1:]
top = 200
if "--top" in args:
    i = args.index("--top")
    top = int(args[i + 1])
    del args[i:i + 2]
t = [json.load(open(p)) for p in args]
a = t[0]
print(f"{a['gpu']}, {a['frames']} frames, pipeline statistics: {'yes' if a['pipeline_statistics'] else 'NOT AVAILABLE'}\n")
if len(t) == 1:
    print("| pass | ms (shared) | " + " | ".join(n for _, n in COLS) + " | fragment per pixel |\n|" + "---|" * (len(COLS) + 3))
    rows = sorted(a["passes"], key=lambda r: -(r["gpu_ms_p50"] or 0))[:top]
    for r in rows:
        print(f"| {r['pass']}{' (raw encoder: partly not counted)' if r['raw_encoder'] else ''} | {ms(r)} | "
              + " | ".join(cell(r, k) for k, _ in COLS) + f" | {over(r)} |")
    f = a["frame"]
    print("| **frame** | | " + " | ".join(cell(f, k) for k, _ in COLS) + " | |")
    print(f"\nUploads outside passes {cell(f, 'upload_bytes_outside_passes')} B, submits by layers {cell(f, 'other_submits')} per frame (their GPU work is not in the table).")
else:
    b = t[1]
    A, B = ({r["pass"]: r for r in x["passes"]} for x in (a, b))
    print("| pass | counter | before | after | change |\n|---|---|---|---|---|")
    for n, ra, rb in [("**frame**", a["frame"], b["frame"])] + [(n, A.get(n, {}), B.get(n, {})) for n in dict.fromkeys([*A, *B])]:
        for k, c in COLS:
            x, y = val(ra, k) or 0, val(rb, k) or 0
            if abs(y - x) > 0.005 * max(x, y):
                print(f"| {n} | {c} | {num(x)} | {num(y)} | {f'{100 * (y - x) / x:+.1f}%' if x else 'new'} |")
