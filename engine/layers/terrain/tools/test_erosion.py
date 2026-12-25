"""Fast checks for erosion with rock memory (ADR 0173). CPU only, small windows."""
import numba as nb
import numpy as np

import erosion as er
import landform as lf
from landform import oj
from test_landform import I, J, mountain

FEW = er.Options(steps=(8, 4, 2))


def test_same_bits_on_any_number_of_threads():
    h = mountain(256, 4 * I, 4 * J, 23)
    most = nb.get_num_threads()
    a = er.grow(h, 23, 4 * I, 4 * J, FEW, 1)[0]
    nb.set_num_threads(1)
    b = er.grow(h, 23, 4 * I, 4 * J, FEW, 1)[0]
    nb.set_num_threads(most)
    np.testing.assert_array_equal(a, b)


def test_broad_shape_stays_the_surveys():
    h = mountain(512, 4 * I, 4 * J, 23)
    new, base, _ = er.grow(h, 23, 4 * I, 4 * J, er.Options(steps=(40, 10)), 0)
    d = er.low(new - base, 40)[128:-128, 128:-128]  # about 250 m
    assert np.abs(new - base)[128:-128, 128:-128].max() > 1
    assert np.abs(d).max() < 0.5


def test_overlapping_window_ramps_sum_to_one():
    # Windows that overlap by skip + width + skip add up to one mountain without a seam.
    skip, width, n = 16, 200, 1024
    r, lap = lf.fade(n, skip, width), 2 * skip + width
    np.testing.assert_allclose(r[-lap:] + r[:lap], 1, atol=1e-12)


def test_loose_rock_rests_at_its_angle():
    jac = lf.jacobian(22)
    dist = lf.distances(jac)
    z, d = np.zeros((96, 96)), np.zeros((96, 96))
    d[48, 48] = 200.0
    for _ in range(3000):
        d = er.slump(z, d, dist, 0.67)
    assert abs(d.sum() - 200) < 1e-6
    assert lf.slope(d, jac).max() < 0.8


def test_strong_beds_hold_steeper_than_partings():
    o = er.Options()
    e, m = er.coordinates(4 * I, 4 * J, 1 << 23, 256)
    kay, lim = er.rock(mountain(256, 4 * I, 4 * J, 23), np.ones((256, 256)), e, m, 1.2, *[np.array(v) for v in (o.beds, o.joints, o.ledges)],
                       o.bedding, o.ledge, o.stand, o.weak)
    assert lim.min() >= o.weak - 1e-6 and lim.max() > 4
    assert np.corrcoef(kay.ravel(), lim.ravel())[0, 1] < -0.4
