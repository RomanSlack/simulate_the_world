"""What ADR 0092 promises about the joint blocks themselves (the pages: test_wasatch_rock.py)."""
import argparse

import numpy as np
import pytest

import wasatch_rock as rock
from wasatch_rock import BLOCK, SETS, bp, hp, oj

I, J = 938 * 4 * bp.PAGE, 8476 * 4 * bp.PAGE  # an L23 cell inside the Olympus window


def options():
    p = argparse.ArgumentParser()
    rock.options(p)
    return p.parse_args([])


def survey(n, i0=0):
    """Gentle ground, a steep face that runs with i, gentle ground: L23 cells from (I + i0, J)."""
    x, y = np.meshgrid(np.arange(n) + i0, np.arange(n))
    return 2300 + 0.05 * y + 260 / (1 + np.exp(-(y - n / 2) / 22)) + 1.5 * np.cos(x / 9) * np.exp(-((y - n / 2) / 60) ** 2)


def angle(a, b):
    return np.degrees(np.arccos(min(abs(a @ b), 1.0)))


def test_sets_and_sizes_are_the_stated_ones():
    bed = np.array([-0.53, 0.77, 0.37]) / np.linalg.norm([-0.53, 0.77, 0.37])
    assert angle(SETS[2], bed) < 0.1 and angle(BLOCK[1], bed) < 0.1
    assert angle(BLOCK[2], bed) > 89
    assert [b[0] for b in options().blocks] == [48, 20, 8]


@pytest.mark.xfail(strict=True, reason="bug: ADR 0092 says the third set is square to both; it is 78 degrees from the clefts")
def test_third_set_is_square_to_the_clefts():
    assert angle(BLOCK[2], BLOCK[0]) > 89


@pytest.mark.parametrize("size", [48.0, 20.0, 8.0])
def test_slabs_have_one_pair_of_planes_and_the_stated_spacing(size):
    c = np.arange(-60 * size, 60 * size, size / 16)
    got = [rock.cell_of(v, size, 503) for v in c]
    k = np.array([g[0] for g in got])
    lo, hi = (np.array([g[q] for g in got]) for q in (1, 2))
    assert (lo <= 0).all() and (hi > 0).all() and (np.diff(k) >= 0).all()
    wide = (hi - lo) / size
    assert wide.min() > 0.4 - 1e-9 and wide.max() < 1.6 + 1e-9
    assert all(np.ptp(wide[k == s]) < 1e-9 for s in np.unique(k)), "two widths for one slab"
    assert 0.75 < np.ptp(c) / size / (k[-1] - k[0]) < 1.3


def test_blocks_are_fixed_to_the_planet():
    """The same ground from two windows gives the same blocks."""
    n, shift = 384, 64
    out = []
    for i0 in (0, shift):
        h = survey(n, i0).astype(np.float64)
        fr = hp.frame(23, I + i0, J, n)
        out.append(rock.stack(h, np.ones_like(h, np.float32), fr, BLOCK, np.linalg.inv(BLOCK), 20 * np.array([1.0, 0.8, 1.0]), 0.25, 600))
    m = 40  # a block's centre may lie outside a window
    a, b = out[0][m:-m, shift + m:-m], out[1][m:-m, m:-shift - m]
    moved = np.abs(a - survey(n)[m:-m, shift + m:-m]) > 0.5
    print("cells moved by blocks", moved.mean(), "different", (np.abs(a - b) > 0.05).mean())
    assert moved.mean() > 0.2
    assert (np.abs(a - b) > 0.05).mean() < 0.005


@pytest.fixture(scope="module")
def built():
    h = survey(1024)
    return h, *rock.generate(h, I, J, options())


def test_a_run_repeats_and_leaves_quiet_ground(built):
    h, d, _ = built
    assert np.array_equal(d, rock.generate(h, I, J, options())[0])
    assert np.abs(d[700:-700, 600:-600]).max() > 2, "the face did not change"
    assert np.abs(d[:700]).max() < 0.01 and np.abs(d[-700:]).max() < 0.01


@pytest.mark.xfail(strict=True, reason="bug: ADR 0092 says walls are at most 6:1; relax() stops after 3 steps, this face has 9.7:1")
def test_walls_are_at_most_six_to_one(built):
    _, d, h24 = built
    s = h24 + d
    dist, _ = rock.metric(hp.frame(24, 2 * I, 2 * J, len(s)))
    steep = max(np.abs(s[:, 1:] - s[:, :-1]).max() / dist[0], np.abs(s[1:] - s[:-1]).max() / dist[1])
    print("steepest wall", steep)
    assert steep < 6.1
