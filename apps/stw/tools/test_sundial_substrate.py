import unittest

import numpy as np

from sundial_substrate import weights


class SundialTest(unittest.TestCase):
    def setUp(self):
        self.y, self.x = np.mgrid[-48:49, -48:49].astype('f')
        self.valid = np.ones(self.y.shape, bool)

    def test_scree_favors_moderate_slopes(self):
        def at(slope):
            return weights(2900 + slope*self.x, ~self.valid, self.valid)[48, 48]
        self.assertGreater(at(.6)[0], .95)
        self.assertLess(at(.1)[0], .01)
        self.assertLess(at(1.3)[0], .01)
        self.assertLess(at(.6)[1], .01)

    def test_broken_wooded_ground_and_missing_data(self):
        face = 2900 + self.x + 2*np.sin(self.y)
        np.testing.assert_allclose(weights(face, self.valid, self.valid)[48, 48, 1:], 1)
        self.valid[:, 48:] = False
        field = weights(face, self.valid, self.valid)
        np.testing.assert_equal(field[:, 48:, 3], 0)
        self.assertGreater(field[48, 22, 3], field[48, 43, 3])
