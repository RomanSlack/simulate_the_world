"""geology-0012: vertical repeat in the sunlit Big Cottonwood wall at 1280 x 720.

Use --stand 40.622750,-111.754933,45,-40 --eye 60 --utc 2012-06-25T21:00
--materials analytic --rock --forest --taa on --warm 400. Keep the crop and lag
interval fixed across runs. This measures regularity, not realism or albedo.
"""
import sys

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter


def measure(path):
    with Image.open(path) as image:
        assert image.size == (1280, 720), "fixed-pose check needs a 1280 x 720 capture"
        rgb = np.asarray(image.convert("RGB"), dtype=float)
    y = rgb[144:470, 245:495] @ np.array([0.2126, 0.7152, 0.0722])
    detail = y - gaussian_filter(y, 6)
    peak, lag = max((np.corrcoef(detail[:-k].ravel(), detail[k:].ravel())[0, 1], k)
                    for k in range(16, 33))
    print(f"{path}: peak {peak:.3f} at {lag} px, mean luma {y.mean():.2f}/255")


if __name__ == "__main__":
    for path in sys.argv[1:]:
        measure(path)
