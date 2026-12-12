"""Spectral Rrs and attenuation (a + bb) of every IOP set in iop_sets.json, for the
engine's band integration (stw_water_lakes::optics, Rec.709 bands under the TSIS sun as
stw_ocean::bio does). Writes iop_spectra.json next to iop_sets.json (small, committed).

Usage: python3 -I tools/iop_spectra.py   (needs numpy; lake_iops imports ocean's bio_optics)
"""
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import lake_iops as L  # noqa: E402

sets = L.load_sets()
out = {"schema": "stw.water-lakes.iop-spectra/1", "source": "tools/lake_iops.py over iop_sets.json",
       "wavelength_nm": [float(w) for w in L.WL], "sets": {}}
for name, entry in sets.items():
    if not isinstance(entry, dict) or "chl" not in entry:
        continue
    p = L.params(entry)
    a, bb = L.iops(L.WL, p)
    # Engine channels (water-lakes-0009): OLI-band values with R = B4, G = B3, B = B2, the
    # convention terrain's measured albedo uses (ADR 0016: 630 / 550 / 445 nm as linear
    # Rec.709), so a lake and the land beside it read the satellite colour the same way.
    rsr = L.oli_rsr()
    band = lambda v_of_wl, b: float(np.sum(v_of_wl(rsr[b][0]) * rsr[b][1]) / np.sum(rsr[b][1]))  # noqa: E731
    kfun = lambda w: np.add(*L.iops(w, p))  # noqa: E731
    out["sets"][name] = {"rrs": [round(float(x), 7) for x in L.rrs(L.WL, p)],
                         "k": [round(float(x), 6) for x in (a + bb)],
                         "rrs_rgb_oli": [round(band(lambda w: L.rrs(w, p), b), 6) for b in ("B4", "B3", "B2")],
                         "k_rgb_oli": [round(band(kfun, b), 5) for b in ("B4", "B3", "B2")]}
json.dump(out, open(os.path.join(HERE, "..", "iop_spectra.json"), "w"))
print(list(out["sets"]))
