"""python3 -m pytest layers/materials/tools/test_spectra_to_rgb.py (or run the file)."""
import numpy as np

from spectra_to_rgb import CMF, SUN, WL, XYZ_TO_709, to_bands, to_lab, to_rgb


def test_flat_spectrum_keeps_its_value():
    assert np.allclose(to_rgb(WL, np.full(len(WL), 0.18)), 0.18, atol=1e-9)


def test_tables_are_the_engine_s():
    assert abs(CMF[:, 1].sum() - 106.857) < 0.01  # celestial's own check of y-bar
    assert abs(SUN.sum() - 739.4) < 0.1 and len(SUN) == 470  # 360 to 830 nm, W m^-2


def test_linear_and_grid_independent():
    q = 0.1 + 0.3 / (1 + np.exp(-(WL - 600) / 15))
    a, b = to_rgb(WL, q), to_rgb(WL[::5], q[::5])
    assert np.allclose(a, b, atol=1e-3) and np.allclose(to_rgb(WL, 2 * q), 2 * a)
    assert np.allclose(to_rgb(WL[::-1], q[::-1]), a)
    assert np.allclose(to_bands(WL[::-1], q[::-1]), to_bands(WL, q))


def test_order_and_hue():
    leaf = 0.05 + 0.06 * np.exp(-((WL - 550) / 35) ** 2)
    r, g, b = to_rgb(WL, leaf)
    assert g > r > 0.04 and g > b > 0.04
    r, g, b = to_rgb(WL, np.where(WL > 580, 0.5, 0.05))
    assert r > 0.4 and b < 0.06


def test_macbeth_foliage():
    # ColorChecker "foliage", BabelColor average, 380 to 720 nm by 20. The colour-science library
    # with the same observer, matrix and sun gives (0.1047, 0.1500, 0.0517); all 24 chips agree
    # within 0.0016 (checked 2026-12-24).
    q = [.051, .056, .058, .060, .062, .065, .075, .145, .184, .149, .122, .109, .104, .109, .114, .112, .115, .125]
    assert np.abs(to_rgb(np.arange(380, 721, 20), q) - [0.105, 0.150, 0.052]).max() < 0.003


def test_bad_channels_and_coverage():
    q = np.full(len(WL), 0.3)
    q[10] = np.nan
    assert np.allclose(to_rgb(WL, q), 0.3)
    assert to_rgb(WL[WL > 450], q[WL > 450]) is None


def test_lab_white_is_neutral():
    assert np.allclose(to_lab([1.0, 1.0, 1.0]), [100, 0, 0], atol=1e-6)


if __name__ == "__main__":
    for k, f in list(globals().items()):
        if k.startswith("test_"):
            f(), print("ok", k)
