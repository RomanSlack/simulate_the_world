#!/usr/bin/env python3
"""camera-optics-0014: tune the cinematic grade offline.

Inverts the DoRF response (pass.rs CameraResponse::DorfDigitalMedian) on a look-off live
render to recover the sensor signal (exact below sensor saturation; clipped pixels stay at
saturation), applies AgX with CDL grades as optics.slang `agx_look`, and prints frame
statistics: L* mean, p5, p95, L* std (contrast), mean C*, share of pixels at display white.

    python3 co14_look_tune.py OFF.png OUT_SHEET.jpg [power,sat[,exposure_stops] ...]
"""
import sys

import numpy as np
from PIL import Image

N, K = 1.0976, 0.2343 ** 1.0976
M = 0.18 / 0.104  # metered level (10.4% of saturation) to AgX middle grey


def cols(m):
    return np.array(m, dtype=np.float64).T


T2020 = cols([[0.6274, 0.0691, 0.0164], [0.3293, 0.9195, 0.0880], [0.0433, 0.0113, 0.8956]])
INS = cols([[0.856627153315983, 0.137318972929847, 0.11189821299995], [0.0951212405381588, 0.761241990602591, 0.0767994186031903],
            [0.0482516061458583, 0.101439036467562, 0.811302368396859]])
OUTS = cols([[1.1271005818144368, -0.1413297634984383, -0.14132976349843826], [-0.11060664309660323, 1.157823702216272, -0.11060664309660294],
             [-0.016493938717834573, -0.016493938717834257, 1.2519364065950405]])
T709 = cols([[1.6605, -0.1246, -0.0182], [-0.5876, 1.1329, -0.1006], [-0.0728, -0.0083, 1.1187]])


def srgb_enc(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)


def srgb_dec(v):
    return np.where(v <= 0.04045, v / 12.92, np.power((v + 0.055) / 1.055, 2.4))


def agx(rgb, power, sat):
    x = rgb @ T2020.T @ INS.T
    x = np.clip((np.log2(np.maximum(x, 1e-10)) + 12.47393) / (4.026069 + 12.47393), 0, 1)
    x = 15.5 * x**6 - 40.14 * x**5 + 31.96 * x**4 - 6.868 * x**3 + 0.4298 * x**2 + 0.1191 * x - 0.00232
    luma = x @ np.array([0.2126, 0.7152, 0.0722])
    x = luma[..., None] + sat * (np.power(np.maximum(x, 0), power) - luma[..., None])
    x = np.power(np.maximum(x @ OUTS.T, 0), 2.2)
    return np.clip(x @ T709.T, 0, 1)


def stats(lin):
    xyz = lin @ np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]]).T
    w = np.array([0.95047, 1.0, 1.08883])
    f = np.cbrt(np.maximum(xyz / w, 0.008856)) * (xyz / w > 0.008856) + (7.787 * xyz / w + 16 / 116) * (xyz / w <= 0.008856)
    L = 116 * f[..., 1] - 16
    C = np.hypot(500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2]))
    white = (lin.min(-1) > 0.98).mean()
    return f"L* {L.mean():5.1f}  p5 {np.percentile(L, 5):5.1f}  p95 {np.percentile(L, 95):5.1f}  std {L.std():5.1f}  C* {C.mean():5.1f}  white {100 * white:4.1f}%"


def main():
    src, sheet = sys.argv[1], sys.argv[2]
    # power,saturation[,exposure stops]
    grades = [(tuple(map(float, g.split(','))) + (0.0,))[:3] for g in sys.argv[3:]] or [(1, 1, 0), (1.12, 1.13, 0), (1.35, 1.4, 0)]
    v = np.asarray(Image.open(src).convert('RGB'), dtype=np.float64) / 255
    off = srgb_dec(v)
    xn = v * K / np.maximum(1 + K - v, 1e-6)
    signal = np.power(xn, 1 / N) / 1.4677
    print(f"{'off (DoRF)':>14}  {stats(off)}")
    tiles = [v]
    for p, s, e in grades:
        lin = agx(signal * M * 2**e, p, s)
        print(f"{f'agx {p},{s},{e}':>14}  {stats(lin)}")
        tiles.append(srgb_enc(lin))
    h, w = v.shape[:2]
    out = np.concatenate([np.asarray(Image.fromarray((t * 255 + 0.5).astype(np.uint8)).resize((w // 3, h // 3))) for t in tiles], axis=0)
    Image.fromarray(out).save(sheet, quality=88)


if __name__ == '__main__':
    main()
