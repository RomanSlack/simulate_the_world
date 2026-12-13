"""Run with python -m unittest discover -s apps/stw/tools -p test_axiom.py."""
import unittest

import cv2
import numpy as np

import axiom


class AxiomTest(unittest.TestCase):
    def test_watermark_and_sky_excluded(self):
        frame = np.full((480, 854, 3), 100, np.uint8)
        altered = frame.copy()
        altered[:100] = 255
        altered[326:405, 290:560] = 0
        np.testing.assert_allclose(axiom.compare(frame, altered), 0, atol=1e-9)
        np.testing.assert_allclose(axiom.compare(frame, frame + 10), [10, 10, 0, 0], atol=.001)

    def test_horizontal_motion(self):
        cv2.setNumThreads(2)
        frame = np.random.default_rng(1).integers(0, 256, (480, 854), dtype=np.uint8)
        delta = axiom.motion(frame, np.roll(frame, 5, axis=1))
        np.testing.assert_allclose(np.nanmedian(delta, axis=0), [5, 0], atol=.1)
