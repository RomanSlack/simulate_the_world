"""The rock score's slope must not depend on the direction a slope faces (cube cells are skewed).
Usage: python3 test_build_rock.py"""
import unittest

import numpy as np

import build_rock as br


class Slope(unittest.TestCase):
    def test_plane_reads_its_slope_in_every_direction(self):
        level, face, i, j = 23, 4, 3754 * 64, 33728 * 64  # Mount Olympus side of the field
        ii, jj = np.meshgrid(np.arange(-2, 66) + i, np.arange(-2, 66) + j)
        lat, lon = br.cell_latlon(face, level, ii, jj)
        y = np.radians(lat - lat[34, 34]) * 6371008.8
        x = np.radians(lon - lon[34, 34]) * 6371008.8 * np.cos(np.radians(lat[34, 34]))
        dx, dy = br.cell_metres(level, face, i + 32, j + 32)
        c = br.axis_cos(level, face, i + 32, j + 32)
        for azimuth in range(0, 360, 15):
            a = np.radians(azimuth)
            h = -np.tan(np.radians(47.0)) * (np.sin(a) * x + np.cos(a) * y)
            q = br.page_q(h, dx, dy, c)
            self.assertLess(np.abs(q - 47.0).max(), 0.2, f"facing {azimuth}")


if __name__ == "__main__":
    unittest.main()
