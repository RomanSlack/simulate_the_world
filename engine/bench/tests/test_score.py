"""bench/mountains/score.py on made-up pictures (no photo, no GPU): python3 bench/tests/test_score.py"""
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "mountains"))
import score as S  # noqa: E402

H, W = 240, 360
rng = np.random.default_rng(1)
yy, xx = np.mgrid[0:H, 0:W]
ridge = 90 + 25 * np.sin(xx / 23) + 12 * np.sin(xx / 7)
M = yy > ridge
sky = np.array([150.0, 190.0, 235.0])


def picture(rock):
    return np.where(M[..., None], np.broadcast_to(rock, (H, W))[..., None], sky).astype(float)


photo = picture(90 + 25 * np.sin(xx / 5 + yy / 9))
flat = picture(np.full((H, W), 90.0))
(sp, bp), (sf, bf) = (S.stats(p, M, None, []) for p in (photo, flat))
for k, band in (("relief_4_16px", "4-16px"), ("relief_16_64px", "16-64px")):
    assert sp[k] > 0.02, (k, sp[k])
    # One flat tone under a bright sky has no gullies: the skyline must not count as relief.
    assert sf[k] < 1e-6, f"flat mountain scores {k} {sf[k]:.3f} (photo {sp[k]:.3f})"
    assert S.structure_corr(bp[band][M], bf[band][M]) == 0.0
    assert S.structure_corr(bp[band][M], bp[band][M]) > 0.999
print("ok")
