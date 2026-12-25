#!/usr/bin/env python3
"""Build the measured optics table: docs/research/measured-optics.md (between its markers) and
layers/materials/data/measured_optics.json, from downloaded spectral libraries.

    measured_optics.py [--data DIR]     default $STW_DATA/raw/spectral_libraries

The entries (which files stand for which material) are in measured_optics_entries.py. Sources:
  splib07a/   USGS Spectral Library v7, ASCII (public domain), doi:10.3133/ds1035
  eco/s/      ECOSTRESS / ASTER library text files, speclib.jpl.nasa.gov/ecospeclibdata/<name>
  ecosis/     CSV files of EcoSIS packages (data.ecosis.org), one per entry's source
"""
import argparse
import csv
import fnmatch
import functools
import json
import os
import pathlib

import numpy as np

from measured_optics_entries import ENTRIES, SOURCES
from spectra_to_rgb import to_bands, to_lab, to_rgb

ENGINE = pathlib.Path(__file__).resolve().parents[3]
DOC = ENGINE / "docs/research/measured-optics.md"
OUT = ENGINE / "layers/materials/data/measured_optics.json"


@functools.cache
def splib_wl(root):
    d = root / "splib07a/ASCIIdata_splib07a"
    return {k: np.loadtxt(next(d.glob(f"splib07a_Wavelengths_{k}*")), skiprows=1) * 1000
            for k in ("ASD", "BECK", "AVIRIS")}


def read_splib(root, pat):
    for f in sorted((root / "splib07a/ASCIIdata_splib07a").glob("Chapter*/splib07a_*.txt")):
        name = f.name[9:-4]
        if not fnmatch.fnmatch(name, pat):
            continue
        k = next((k for k in ("ASD", "BECK", "AVIRIS") if "_" + k in name), None)
        v = np.loadtxt(f, skiprows=1, encoding="latin1")
        v[v < -1e30] = np.nan  # USGS deleted-channel marker
        if k and len(v) == len(splib_wl(root)[k]):
            yield name, splib_wl(root)[k], v


def read_eco(root, pat):
    for f in sorted((root / "eco/s").iterdir()):
        if not fnmatch.fnmatch(f.name, pat):
            continue
        rows = []
        for line in f.read_text(encoding="latin1").splitlines():
            p = line.replace(",", " ").split()
            try:
                rows.append((float(p[0]), float(p[1])))
            except (ValueError, IndexError):
                pass
        if len(rows) > 50:
            a = np.array(rows)
            yield f.name.removesuffix(".spectrum.txt"), a[:, 0] * 1000, a[:, 1] / 100


@functools.cache
def _columns(path):
    """CSV with one spectrum per column, wavelength (nm) first."""
    with open(path, encoding="latin1") as f:
        r = [[c.strip() for c in row] for row in csv.reader(f)]
    a = np.array([[float(c) if c else np.nan for c in row[:len(r[0])]] for row in r[1:] if row and row[0]])
    return r[0], a


def read_columns(root, pat):
    """pat: 'file.csv|column glob'"""
    fn, col = pat.split("|")
    for f in sorted((root / "ecosis").glob(fn)):
        head, a = _columns(f)
        for i, h in enumerate(head[1:], 1):
            if h and fnmatch.fnmatch(h, col):
                yield f"{f.stem}:{h}", a[:, 0], a[:, i]


@functools.cache
def _rows(path):
    with open(path, encoding="latin1") as f:
        r = csv.reader(f)
        head = next(r)
        num = [i for i, h in enumerate(head) if h.isdigit()]
        return head, np.array([head[i] for i in num], float), [
            ({h: row[i] for i, h in enumerate(head) if not h.isdigit()},
             np.array([float(row[i]) if row[i] not in ("", "NA") else np.nan for i in num])) for row in r]


def read_rows(root, pat):
    """pat: 'file.csv|field=glob|...', one spectrum per row, wavelengths as numeric headers."""
    fn, *conds = pat.split("|")
    _, wl, rows = _rows(root / "ecosis" / fn)
    conds = [c.split("=", 1) for c in conds]
    for meta, v in rows:
        if all(fnmatch.fnmatch(meta[k], g) for k, g in conds):
            yield f"{fn}:{next(iter(meta.values()))}", wl, v


READERS = {"splib": read_splib, "eco": read_eco, "columns": read_columns, "rows": read_rows}


def stats(root, specs):
    """median, 10 and 90 percentile per channel, median MODIS-band reading, count, names"""
    rgb, band, names = [], [], []
    for reader, pat in specs:
        n0 = len(rgb)
        for name, wl, q in READERS[reader](root, pat):
            c = to_rgb(wl, q)
            if c is None or not (-0.02 < c.min() and c.max() < 1.2):
                continue
            ok = np.isfinite(q)
            rgb.append(c), band.append(to_bands(wl[ok], q[ok])), names.append(name)
        if len(rgb) == n0:
            raise SystemExit(f"no spectra match {reader} {pat}")
    a = np.array(rgb)
    lo, mid, hi = np.percentile(a, [10, 50, 90], axis=0)
    return dict(rgb=mid, lo=lo, hi=hi, n=len(a), band=np.median(band, axis=0), spectra=names)


def fmt(v):
    return " / ".join(f"{max(x, 0):.3f}" for x in v)  # below 0 is out of the Rec.709 gamut: use 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", type=pathlib.Path,
                    default=pathlib.Path(os.environ.get("STW_DATA", "/data/stw")) / "raw/spectral_libraries")
    root = ap.parse_args().data
    out, md, group = {}, [], None
    for e in ENTRIES:
        r = stats(root, e["r"])
        t = stats(root, e["t"]) if e.get("t") else None
        if e["group"] != group:
            group = e["group"]
            md += ["", f"### {group}", "",
                   "| id | material | reflectance R / G / B | 10 to 90% | transmittance R / G / B | Lab of reflectance | n | source |",
                   "|---|---|---|---|---|---|---|---|"]
        lab = to_lab(r["rgb"])
        md.append(f"| `{e['id']}` | {e['label']} | **{fmt(r['rgb'])}** | {(fmt(r['lo']) + ' to ' + fmt(r['hi'])) if r['n'] > 1 else 'one sample'} | "
                  f"{('**' + fmt(t['rgb']) + '**') if t else '-'} | {lab[0]:.0f}, {lab[1]:+.0f}, {lab[2]:+.0f} | "
                  f"{r['n']}{'/' + str(t['n']) if t else ''} | {', '.join(SOURCES[s] for s in e['src'])} |")
        out[e["id"]] = dict(label=e["label"], group=group, src=e["src"],
                            **{k: np.round(v, 4).tolist() for k, v in r.items() if k in ("rgb", "lo", "hi", "band")},
                            n=r["n"], spectra=r["spectra"][:40],
                            **(dict(trans=np.round(t["rgb"], 4).tolist(), trans_lo=np.round(t["lo"], 4).tolist(),
                                    trans_hi=np.round(t["hi"], 4).tolist(), trans_n=t["n"]) if t else {}))
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(json.dumps(out, indent=1) + "\n")
    text = DOC.read_text()
    a, b = "<!-- table:begin (tools/measured_optics.py) -->", "<!-- table:end -->"
    DOC.write_text(text.split(a)[0] + a + "\n" + "\n".join(md) + "\n\n" + b + text.split(b)[1])
    print(f"{len(out)} entries")


if __name__ == "__main__":
    main()
