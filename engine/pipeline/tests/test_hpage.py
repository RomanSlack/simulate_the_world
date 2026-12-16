"""stw.hpage/1 encode/decode round trips."""
import numpy as np

from pipeline.tile import hpage
from pipeline.tile.build import quantize


def test_header_is_64_bytes_and_round_trips():
    rng = np.random.default_rng(3)
    q = rng.integers(0, 65535, (hpage.SIDE, hpage.SIDE)).astype(np.uint16)
    b = hpage.encode((4, 9, 123, 456), q, 1234.5, 0.125, build_id=2**63 + 5, source_mask=3)
    h, q2 = hpage.decode(b)
    assert h["key"] == (4, 9, 123, 456) and h["offset"] == 1234.5 and h["scale"] == 0.125
    assert h["build_id"] == 2**63 + 5 and h["source_mask"] == 3 and h["codec"] == 2
    assert np.array_equal(q, q2)
    assert b[:4] == b"STWP" and len(hpage.HEADER.pack(b"STWP", 1, 1, 0, 0, 0, 0, 256, 2, 1, 2, 0.0, 1.0, 0, 0)) == 64


def test_nodata_and_wraparound():
    rng = np.random.default_rng(4)
    q = (rng.integers(0, 3, (hpage.SIDE, hpage.SIDE)).cumsum(1) * 997 % 65535).astype(np.uint16)
    q[:, :17] = hpage.NODATA_U16
    q[100:120, 50:60] = hpage.NODATA_U16
    for codec in (1, 2):
        _, q2 = hpage.decode(hpage.encode((0, 1, 0, 0), q, 0.0, 1.0, codec=codec))
        assert np.array_equal(q, q2)


def test_quantize_lattice_and_f32_fallback():
    v = np.linspace(-500, 3000, hpage.SIDE ** 2).reshape(hpage.SIDE, hpage.SIDE)
    v[0, 0] = np.nan
    d, q, off = quantize(v, 1 / 16)
    assert d == hpage.DT_U16
    _, h = hpage.decode_heights(hpage.encode((0, 1, 0, 0), q, off, 1 / 16, dtype=d))
    assert np.isnan(h[0, 0]) and np.nanmax(np.abs(h - v)) <= 1 / 32
    assert np.all(np.mod(h[1:, 1:] * 16, 1) == 0)  # on the shared lattice
    v2 = v * 4  # range 14,000 m > 65,534 steps of 1/16
    d, q, off = quantize(v2, 1 / 16)
    assert d == hpage.DT_F32
    _, h = hpage.decode_heights(hpage.encode((0, 1, 0, 0), q, off, 1 / 16, dtype=d))
    assert np.nanmax(np.abs(h - v2)) <= 1 / 32 and np.all(np.mod(h[1:, 1:] * 16, 1) == 0)
