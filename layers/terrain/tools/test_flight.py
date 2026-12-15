"""Offline checks for the flight page maker, run with the flight Python environment."""
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

import alpine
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

    def test_ridges_expose_rock_only_in_missing_pixels(self):
        height = np.broadcast_to(4500+80*np.arange(24), (1, 24, 24)).astype(np.float32)
        color = np.full((4, 20, 20), 5100, np.uint16)
        color[:, 10, 10] = 0
        flight.fill_alpine_gaps(color, height, 35)
        self.assertLess(color[0, 10, 10], 2000)
        self.assertEqual(color[0, 10, 9], 5100)
        self.assertEqual(color[3, 10, 10], 0)

    def test_canopy_uses_infrared_and_leaves_water_alone(self):
        raw = np.full((4, 4, 4), 500, np.uint16)
        raw[3, :, 1] = 3500
        raw[:, :, 3] = 0
        a = flight.color_data(raw)
        self.assertGreater(a[1, 1, 1], a[1, 1, 0])
        self.assertEqual(a[3, 1, 3], 0)
        self.assertEqual(a[3, 1, 1], 1)

    def test_measured_snow_only_restores_missing_cells(self):
        data = np.zeros((4, 1, 4), np.uint16)
        data[:, :, 2] = 2700
        green = np.array([[4700, 4700, 4700, 0]], dtype=np.uint16)
        swir = np.array([[530, 5100, 530, 530]], dtype=np.uint16)
        alpine.restore_snow(data, green, swir)
        self.assertGreater(data[0, 0, 0], data[0, 0, 1])
        self.assertTrue((data[:, 0, 2] == 2700).all())
        self.assertTrue((data[:, 0, 3] == 0).all())
        self.assertTrue((data[3, 0, :2] == 0).all())

    def test_missing_relief_keeps_copernicus_data(self):
        # A failed optional 3DEP inset must not discard measured terrain.
        def fetch(kind, *args):
            if kind == "relief":
                raise flight.rasterio.errors.RasterioIOError("timeout")
            return np.ones((1, 1, 1), np.float32)

        with tempfile.TemporaryDirectory() as root, patch.object(flight, "fetch", side_effect=fetch) as read, \
                patch.object(flight, "aerial_detail"), patch.object(flight, "report"), \
                patch.object(flight, "SAMPLES", dict.fromkeys(flight.SAMPLES, 10)):
            with patch.object(flight, "STW", Path(root)):
                point = (37.5, -119.5)
                flight.download(point, point, Path(root), Path(root))
                self.assertFalse(any(c.args[0] == "relief" for c in read.call_args_list))
                (Path(root)/"proj").mkdir()
                (Path(root)/"proj/us_noaa_g2018u0.tif").touch()
                layers = flight.download(point, point, Path(root), Path(root))
                self.assertTrue(any(c.args[0] == "relief" for c in read.call_args_list))
            self.assertIn("height", layers)
            self.assertNotIn("relief", layers)

    def test_elevation_source_uses_northwest_corner(self):
        self.assertTrue(flight.source("relief", 37, -120).endswith("/n38w120/USGS_13_n38w120.tif"))

    def test_missing_30m_tile_tries_90m(self):
        missing = flight.rasterio.errors.RasterioIOError("HTTP response code: 404")
        with patch.object(flight.rasterio, "open", side_effect=[missing, "coarse"]) as read:
            self.assertEqual(flight.open_tile("height", 1, 180), "coarse")
            self.assertEqual(read.call_args.args, (flight.source("far", 1, -180),))

    def test_interrupted_transfer_leaves_no_cached_pages(self):
        error = flight.rasterio.errors.RasterioIOError("timeout")
        with tempfile.TemporaryDirectory() as root, patch.object(flight, "CACHE", Path(root)), \
                patch.object(flight, "fetch", side_effect=error), patch.object(flight, "aerial_detail"), \
                patch.object(alpine, "snow_bands", return_value=None):
            with self.assertRaises(flight.rasterio.errors.RasterioIOError):
                flight.prepare(46.58, 8.01)
            self.assertEqual(list(Path(root).rglob("pages")), [])

    def test_shared_edges_and_dateline(self):
        class Base:
            level = 11

            def sample(self, face, x, y):
                return np.zeros((1, len(x)))

        mips = {18: np.full((1, 4, 4), 100., np.float32), "geoid": lambda y, x: x}
        def tile(i):
            return flight.sample(mips, Base(), (0, 180), (.28, .28), 18, 3,
                                 np.array([i]), np.array([2048]))[0, 0]
        left, right = tile(2047), tile(2048)
        np.testing.assert_array_equal(left[:, -4:], right[:, :4])
        self.assertLess(np.max(np.abs(right-280)), .1)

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
