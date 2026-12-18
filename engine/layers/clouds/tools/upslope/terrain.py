"""Build a smoothed one-degree air-flow surface from a GLO-30 DEM, north first."""
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

if __name__ == "__main__":
    dem = np.asarray(Image.open(sys.argv[1]), dtype=np.float32)
    assert dem.shape == (3600, 3600) and np.isfinite(dem).all()
    z = dem.reshape(720, 5, 720, 5).mean(axis=(1, 3))
    # Suppress individual crags below the width of a rising parcel.
    path = Path(sys.argv[2])
    path.parent.mkdir(parents=True, exist_ok=True)
    gaussian_filter(z, (3, 4)).astype("<f4").tofile(path)
