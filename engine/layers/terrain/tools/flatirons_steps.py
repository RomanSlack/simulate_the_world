"""Plates and runnels of a dip slope: flatirons_steps.py FILE.tif E N ... (256 m windows, 1 m lidar), or --raw H.f32 (south row first).

Everything is measured on the bed: q is the height through the beds (m, along the pole), u runs along the strike,
v down the dip. Runnels: lows of q along u against its 33 m mean, at least 0.5 m deep. Plates: runs along u where q
keeps within 0.4 m over 4 m or more; steps: jumps of q between neighbouring plates."""
import sys

import numpy as np
from scipy.ndimage import map_coordinates, uniform_filter1d
from scipy.signal import find_peaks

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import flatirons_measure as fm


def measure(w, half=90):
    n = w.shape[0]
    a, nb = np.radians(fm.AZ), fm.bed()
    gap, deep, plate, step, flat = [], [], [], [], []
    for v in np.arange(-half, half, 6.0):
        u = np.arange(-half, half, 1.0)
        x, y = -np.cos(a) * u + np.sin(a) * v, np.sin(a) * u + np.cos(a) * v
        z = map_coordinates(w, [y + n / 2 - .5, x + n / 2 - .5], order=1, mode="nearest")
        q = nb[0] * x + nb[1] * y + nb[2] * z
        r = q - uniform_filter1d(q, 33)
        p, k = find_peaks(-r, prominence=.5)
        gap += list(np.diff(p)); deep += list(k["prominences"])
        i = 0; last = None
        while i < len(q):
            j = i + 1
            while j < len(q) and np.ptp(q[i:j + 1]) < .4: j += 1
            if j - i >= 4:
                m = q[i:j].mean()
                if last is not None and abs(m - last) > .4: step.append(abs(m - last))
                last = m; plate.append(j - i); i = j
            else: i += 1
        flat.append(sum(p for p in plate) / 1)
    q = lambda v: np.round(np.quantile(v, [.1, .25, .5, .75, .9]), 2).tolist() if len(v) else []
    return dict(gap=q(gap), deep=q(deep), plate=q(plate), share=round(sum(plate) / (2 * half * len(np.arange(-half, half, 6.0))), 3), step=q(step), n=len(step))


if __name__ == "__main__":
    if sys.argv[1] == "--raw":
        h = np.fromfile(sys.argv[2], "<f4"); k = int(round(h.size ** .5))
        print(measure(h.reshape(k, k)))
    else:
        t = fm.ls.load(sys.argv[1])
        for e, n in zip(sys.argv[2::2], sys.argv[3::2]):
            print(e, n, measure(fm.cut(t, float(e), float(n))[fm.B:-fm.B, fm.B:-fm.B]))
