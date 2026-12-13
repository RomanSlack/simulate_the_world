import unittest

import numpy as np

from sundial_crowns import tuft


class CrownTest(unittest.TestCase):
    def test_measured_tops_horizons_and_connectivity(self):
        v = np.zeros((3, 8), 'f')
        v[:, 6] = [1, 5, 18]
        v[:, 1] = [0, 2, 4]
        meta = np.array([51, 53, 57], 'u4')
        center = np.array([-1792705., -4508175., 4130999.])
        out, bits, ix = tuft(v, meta, center)
        np.testing.assert_array_equal(out[::7, :3], v[1:, :3])
        np.testing.assert_array_equal(bits, np.repeat(meta[1:], 7))
        np.testing.assert_array_equal(ix.reshape(2, 18) // 7, np.repeat([[0], [1]], 18, axis=1))
        # The same samples baked in a different order must make the same crowns.
        rev = tuft(v[::-1], meta[::-1], center)[0]
        np.testing.assert_array_equal(out.reshape(2, 7, 8), rev.reshape(2, 7, 8)[::-1])
