#!/usr/bin/env python3
"""Fetch every raw.pixls.us sample of one camera model and write RAW+JPEG pairs (rpu_pairs.pair).

    python3 -I rpu_model.py OUT_DIR "NIKON CORPORATION/NIKON D80/" [--max 8]
"""
import os
import re
import sys
import tempfile
import urllib.parse
import urllib.request

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rpu_pairs import ROOT, UA, exif_ev100, ls, pair  # noqa: E402


def main():
    out, model = sys.argv[1], sys.argv[2]
    mx = int(sys.argv[sys.argv.index("--max") + 1]) if "--max" in sys.argv else 8
    os.makedirs(out, exist_ok=True)
    url = ROOT + urllib.parse.quote(model)
    files = [f for f in ls(url) if not f.endswith("/")][:mx]
    for fn in files:
        name = re.sub(r"[^A-Za-z0-9._-]+", "_", model + urllib.parse.unquote(fn))
        dst = os.path.join(out, name + ".npz")
        if os.path.exists(dst):
            continue
        try:
            with tempfile.NamedTemporaryFile(suffix="_" + urllib.parse.unquote(fn)[-12:], dir="/root") as tf:
                with urllib.request.urlopen(urllib.request.Request(url + fn, headers=UA), timeout=180) as r:
                    while chunk := r.read(1 << 20):
                        tf.write(chunk)
                tf.flush()
                lin, o, clip, meta = pair(tf.name)
                ev = exif_ev100(tf.name)
        except Exception as e:  # one bad file must not stop the batch
            print(fn, "skip", repr(e)[:120], flush=True)
            continue
        meta.update(ev100=ev, bv=ev - 5.0, camera=model)
        np.savez_compressed(dst, lin=lin.astype(np.float32), out=o.astype(np.float32), clipped=clip.astype(np.float32),
                            **{k: np.array(v) for k, v in meta.items()})
        print(fn, {k: (round(v, 3) if isinstance(v, float) else v) for k, v in meta.items()}, flush=True)


if __name__ == "__main__":
    main()
