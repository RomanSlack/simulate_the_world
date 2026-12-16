#!/usr/bin/env python3
"""Plot the Dive path and the cliff-dive replay: distance, speed, v/d.

Inputs are CSVs from the stw-flight-path tool (run from the repo root):
  target/release/stw-flight-path csv layers/flight-camera/testdata/dive-orbit-to-valley.path.toml \
      stand-in/flat:3453 > out/flight-camera/dive.csv
  target/release/stw-flight-path replay bench/scenes/flight-camera/cliff-dive.input \
      > out/flight-camera/cliff-dive.csv
  python3 layers/flight-camera/tools/plot_speed.py out/flight-camera <output.png>
"""
import csv
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

BLUE, ORANGE = "#257de0", "#f47230"  # categorical slots 1 and 2
INK, INK2, GRID = "#191919", "#666666", "#e6e6e6"


def load(path):
    with open(path) as f:
        rows = list(csv.DictReader(f))
    col = lambda k: [float(r[k]) for r in rows]  # noqa: E731
    return {k: col(k) for k in ("t_s", "d_raw_m", "d_eff_m", "speed_m_s", "v_over_d")}


def main():
    src, out = sys.argv[1], sys.argv[2]
    dive = load(f"{src}/dive.csv")
    cliff = load(f"{src}/cliff-dive.csv")
    # Cliff dive: v/d against the raw distance too (shows the filter's lag).
    cliff["v_over_draw"] = [v / d for v, d in zip(cliff["speed_m_s"], cliff["d_raw_m"])]

    plt.rcParams.update({"font.size": 10, "axes.edgecolor": INK2, "axes.labelcolor": INK,
                         "xtick.color": INK2, "ytick.color": INK2, "text.color": INK})
    fig, axes = plt.subplots(3, 1, figsize=(8, 9.6), dpi=130, sharex=True)
    fig.suptitle("Flight camera: the Dive path (playback) and the cliff-dive replay (interactive, k at cap)",
                 fontsize=11, x=0.02, ha="left")

    def style(ax):
        ax.grid(True, color=GRID, linewidth=0.8)
        ax.set_axisbelow(True)
        for s in ("top", "right"):
            ax.spines[s].set_visible(False)

    ax = axes[0]
    ax.plot(dive["t_s"], dive["d_raw_m"], color=BLUE, lw=2, label="Dive onto Twin Peaks (orbit path, k = 0.46 /s)")
    ax.plot(cliff["t_s"], cliff["d_raw_m"], color=ORANGE, lw=2, label="Cliff dive (scripted input, k = 4.47 /s)")
    ax.set_yscale("log")
    ax.set_ylabel("distance to surface d (m)")
    ax.axhline(1e-5, color=INK2, lw=1, ls=":")
    ax.text(42.5, 1.6e-5, "10 um floor", color=INK2, ha="right", fontsize=9)
    ax.annotate("cliff edge: d steps 50 m to 1,750 m", xy=(2.24, 1750), xytext=(4.5, 3e4), color=INK2,
                fontsize=9, arrowprops=dict(arrowstyle="-", color=INK2, lw=0.8))
    ax.legend(loc="upper right", frameon=False, fontsize=9)
    style(ax)

    ax = axes[1]
    ax.plot(dive["t_s"], dive["speed_m_s"], color=BLUE, lw=2)
    ax.plot(cliff["t_s"], cliff["speed_m_s"], color=ORANGE, lw=2)
    ax.set_yscale("log")
    ax.set_ylim(1e-5, 1e7)
    ax.axhline(447.04, color=INK2, lw=1, ls="--")
    ax.text(42.5, 600, "1000 mph (447 m/s)", color=INK2, ha="right", fontsize=9)
    ax.set_ylabel("speed |v| (m/s)")
    ax.text(3.6, 3e-5, "Dive: 3 s hover (speed 0), then up to 1.5e6 m/s at orbit", color=INK2, fontsize=9)
    style(ax)

    ax = axes[2]
    ax.axhline(4.47, color=INK, lw=1.2, ls="--")
    ax.text(42.5, 4.6, "cap R_max = 4.47 /s (S1 stress case)", color=INK, ha="right", fontsize=9)
    ax.plot(dive["t_s"], dive["v_over_d"], color=BLUE, lw=2)
    ax.plot(cliff["t_s"], cliff["v_over_d"], color=ORANGE, lw=2)
    ax.plot(cliff["t_s"], cliff["v_over_draw"], color=ORANGE, lw=1.2, ls=(0, (3, 2)))
    ax.text(3.0, 0.9, "cliff dive v / d_raw: dips after the edge\n(speed lags the 0.5 s distance filter)",
            color=INK2, fontsize=9)
    ax.text(22, 1.25, "Dive v/d 0.5 to 0.8 below 100 km: d is height, not range, so\nv/d = k / sin(-pitch) grows as pitch flattens", color=INK2,
            fontsize=9)
    ax.text(11.2, 3.9, "parked at the floor: v = 0", color=INK2, fontsize=9)
    ax.set_ylim(0, 5)
    ax.set_ylabel("v / d (1/s)")
    ax.set_xlabel("time (s), 100 frames per second")
    style(ax)

    fig.text(0.02, 0.005, "Planet: sphere R = 6,371 km. Surfaces are stand-ins: flat summit at 3,453 m (Dive), vertical "
             "1.7 km cliff (cliff dive).\nSolid v/d = |v| / d_eff, the capped metric.", color=INK2, fontsize=8)
    fig.tight_layout(rect=(0, 0.035, 1, 0.97))
    fig.savefig(out)


if __name__ == "__main__":
    main()
