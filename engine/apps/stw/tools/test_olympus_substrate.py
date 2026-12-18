import unittest

import numpy as np

from olympus_substrate import weights


class SubstrateTest(unittest.TestCase):
    def setUp(self):
        self.y, self.x = np.mgrid[-48:49, -48:49].astype('f')

    def sample(self, elevation, canopy=0, have=True):
        data = dict(dtm=elevation, can=np.full_like(elevation, canopy),
                    have=np.full(elevation.shape, have))
        return weights(data)[48, 48]

    def test_channel_accumulates_more_than_ridge(self):
        slope = 2500 + .6*self.y
        bank = .04*self.x**2
        self.assertGreater(self.sample(slope + bank)[0], self.sample(slope - bank)[0] + .4)

    def test_slab_and_canopy_exclusion(self):
        face = 2600 + .47*self.x + 1.11*self.y
        self.assertGreater(self.sample(face)[1], .95)
        self.assertLess(self.sample(5200 - face)[1], .01)
        np.testing.assert_equal(self.sample(face, canopy=7), 0)
        np.testing.assert_equal(self.sample(face, have=False), 0)
