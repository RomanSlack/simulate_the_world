"""Pyramid and border contract on synthetic data across a cube-face edge (data-pipeline-0004)."""
import numpy as np

from pipeline import catalog, geo
from pipeline.tile import build, hpage, verify


class Analytic:
    """A smooth world-frame surface, no data south of 40 S (to exercise the no-data path)."""

    def heights_src(self, lat, lon):
        h = 800 + 600 * np.sin(np.radians(3 * lon)) * np.cos(np.radians(2 * lat)) + 5 * lat
        h = np.where(lat < -40, np.nan, h)
        return h, np.where(np.isnan(h), -1, 0)


def _build(tmp_path, monkeypatch, name, workers):
    monkeypatch.setattr(build, "BUILDS", tmp_path)
    # level-2 pages (level-10 samples, about 9 km) around the face 0 / face 1 edge at 45 E and
    # the face 0 / face 2 edge near 45 N: 2 x 2 corner region included
    pages = build.pages_for_latlon_box(25.0, 60.0, 30.0, 60.0, 2, step=0.5)
    b = build.Builder(name, Analytic(), 10, 0.25, [catalog.load("egm2008-2_5")], "open", {"test": 1},
                      workers=workers, chunk=2, log=lambda *a: None)
    b.run(pages)
    return tmp_path / name, pages


def test_face_edge_borders_and_consistency(tmp_path, monkeypatch):
    root, pages = _build(tmp_path, monkeypatch, "edge", 1)
    assert len({p[0] for p in pages}) >= 2, "box must straddle a face edge"
    idx = build.load_index(root)
    keys = sorted(idx)
    bad, checked, outside, ex = verify.borders(root, idx, keys)
    assert bad == 0, ex
    # count border samples whose owner is on another face and was compared
    cross = 0
    for (layer, pl, f, pi, pj) in keys:
        cf, ci, cj = build.page_keys(f, pl, pi, pj)
        ring = np.ones(cf.shape, bool)
        ring[hpage.BORDER:-hpage.BORDER, hpage.BORDER:-hpage.BORDER] = False
        other = ring & (cf != f)
        for ff, ii, jj in zip(cf[other], ci[other], cj[other]):
            cross += (layer, pl, int(ff), int(ii) >> 8, int(jj) >> 8) in idx
    assert cross > 1000
    sample_pl = 2
    worst, n = verify.consistency(root, idx, [k for k in keys if k[1] < sample_pl])
    assert n > 0 and worst <= 1.0


def test_cell_keys_across_edge_agree_with_geometry():
    # the canonical key of a sample one cell past a face edge is the cell containing its centre
    f, lv = 0, 10
    i = np.array([(1 << lv)]), np.array([(1 << lv) + 1])
    for ii in i:
        jj = np.array([300])
        cf, ci, cj = geo.canonical_cell(np.array([f]), lv, ii, jj)
        n = geo.cell_point_normal(cf, lv, ci, cj)
        lat, lon = geo.normal_to_latlon(*n)
        g = geo.latlon_to_cell(lat, lon, lv)
        assert (int(g[0][0]), int(g[1][0]), int(g[2][0])) == (int(cf[0]), int(ci[0]), int(cj[0]))
