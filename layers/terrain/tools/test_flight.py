"""Offline checks for the flight page maker, run with the flight Python environment."""
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

import flight


class FlightTests(unittest.TestCase):
    def test_faces_and_edges(self):
        # In particular longitude is a row vector on equatorial faces unless
        # the input lattice has been broadcast before the cube projection.
        for face, (y, x) in enumerate(((0, 0), (0, 90), (90, 0), (0, 180), (0, -90), (-90, 0))):
            self.assertEqual(next(flight.coverage(y, x, 0, 0, 11))[0], face)
        keys = set(flight.coverage(0, 45, .28, .28, 18))
        self.assertEqual({k[0] for k in keys}, {0, 1})
        parents = set(flight.coverage(0, 45, .28, .28, 17))
        for f, i, j in keys:
            self.assertTrue(0 <= i < 4096 and 0 <= j < 4096)
            self.assertIn((f, i//2, j//2), parents)

    def test_dateline_and_hemispheres(self):
        self.assertIn("S34_00_E018_00", flight.source("height", -34, 18))
        self.assertIn("N37W123", flight.source("color", 37, -123))
        self.assertEqual(list(flight.coverage(0, -180, .3, .3, 15)),
                         list(flight.coverage(0, 180, .3, .3, 15)))

    def test_nodata_uses_local_heights_and_leaves_sea_alone(self):
        color = np.full((4, 10, 10), 3800, np.uint16)
        color[:, 0, :2] = 0
        dem = np.full((1, 12, 12), 3200, np.float32)
        dem[0, 0, 0] = 0
        flight.fill_alpine_gaps(color, dem)
        self.assertEqual(color[0, 0, 1], 3800)
        self.assertEqual(color[0, 0, 0], 0)
        self.assertTrue((color[:, 1:, :] == 3800).all())

    def test_cache_hit_offline(self):
        with tempfile.TemporaryDirectory() as root, patch.object(flight, "CACHE", Path(root)):
            pack = Path(root)/flight.VERSION/"46.58_8.01"/"pages"
            pack.mkdir(parents=True)
            with patch.object(flight, "download", side_effect=AssertionError):
                self.assertEqual(flight.prepare(46.58, 8.01), pack)

    @unittest.skipUnless((flight.HEIGHT/"L11.pages").exists(), "requires global terrain")
    def test_offline_ocean_and_poles(self):
        with patch.object(flight, "download", return_value={}), tempfile.TemporaryDirectory() as root, \
                patch.object(flight, "CACHE", Path(root)), patch.dict(os.environ):
            for lat, lon in ((0, -160), (90, 0), (-90, 0), (0, 45)):
                flight.launch(lat, lon, [])
                self.assertGreaterEqual(float(os.environ["STW_FLIGHT_EYE"]), 2250)
                if lon == -160:
                    self.assertGreater(float(os.environ["STW_FLIGHT_EYE"]), 4000)


if __name__ == "__main__":
    unittest.main()
