"""Bare rock moves with new cliffs, and every cell keeps its measured share."""
import numpy as np

import wasatch_rock_field as field


def test_share_kept_and_rock_follows_the_wall():
    rng = np.random.default_rng(1)
    level = np.concatenate([rng.integers(-8, 0, (6, 206)), rng.integers(0, 8, (6, 50))], 1)
    before = ((rng.permuted(level, axis=1) + 0.5) * 2).reshape(6, 16, 16)
    _, changed = field.rerank(before, np.zeros_like(before))
    assert changed == 0
    wall = np.zeros_like(before)
    wall[:, :, 5:8] = 40  # 48 sub-cells turn into a wall, 50 are rock
    words, _ = field.rerank(before, wall)
    after = field.br.decode_margins(words) > 0
    assert (after.reshape(6, -1).sum(1) == 50).all()
    assert after[:, :, 5:8].mean() == 1
