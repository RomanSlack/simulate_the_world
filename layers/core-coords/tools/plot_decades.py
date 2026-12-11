"""Chart for the coords-decades bench scene.

Reads out/coords-decades/frames.jsonl (written by `cargo run --release --bin
coords-decades`) and writes a PNG of worst on-screen error per frame against
camera distance: GPU readback, CPU f32 emulation, naive absolute f32.

Usage: python plot_decades.py <frames.jsonl> <out.png>
"""

import json
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

rows = [json.loads(l) for l in open(sys.argv[1])]
d = [r["dist_m"] for r in rows]


def series(key):
    out = []
    for r in rows:
        v = r[key]["max_px"]
        out.append(v if isinstance(v, (int, float)) and v != float("inf") else None)
    return out


gpu, emu, naive = series("gpu"), series("emu"), series("naive")
diff = [r["gpu_vs_emu_max_px"] for r in rows]

fig, ax = plt.subplots(figsize=(9, 5), dpi=110)
ax.loglog(d, [n if n is not None else float("nan") for n in naive], color="#c8553d", lw=1.8, label="naive absolute f32")
ax.loglog(d, gpu, color="#2a6f97", lw=2.0, label="anchor-relative f32, GPU readback")
ax.loglog(d, emu, color="#7fb7d6", lw=1.0, ls="--", label="anchor-relative f32, CPU emulation")
ax.loglog(d, diff, color="#888888", lw=0.8, ls=":", label="GPU minus CPU emulation")
ax.axhline(0.01, color="#333333", lw=0.8)
ax.text(1.5e-5, 0.012, "target 0.01 px", fontsize=8, color="#333333")
ax.set_xlim(max(d), min(d))
ax.set_ylim(1e-6, 1e4)
ax.set_xlabel("camera distance to target (m)")
ax.set_ylabel("worst on-screen error (px, 1920x1080, 60 deg)")
gmax = max(gpu)
ax.set_title(f"coords-decades: worst GPU error {gmax:.1e} px over 10^7 m to 10^-5 m ({len(rows)} frames)", fontsize=10)
ax.grid(True, which="major", color="#dddddd", lw=0.5)
ax.legend(fontsize=8, loc="upper right")
fig.tight_layout()
fig.savefig(sys.argv[2])
print("wrote", sys.argv[2])
