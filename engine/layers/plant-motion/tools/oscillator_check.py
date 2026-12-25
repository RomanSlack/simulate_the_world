#!/usr/bin/env python3
"""Closed-form plant response against the true damped oscillator (numpy only).

The gust series at a fixed plant is the twin of wind.slang's octaves (cells 74, 27, 9 m carried
at 1.0, 0.85, 0.7 of the mean wind). Truth: x'' + 2 z w x' + w^2 x = w^2 F, integrated at 200 Hz.
Closed form: every octave read once, at its own gain and lag, plus ringing at the plant's own
frequency whose size follows from the octave spectrum. Prints rms of both, correlation of the
forced part, and the share of variance near the natural frequency.
"""
import numpy as np

CELL = np.array([74., 27., 9.]); CARRY = np.array([1., .85, .7]); AMP = np.array([1.05, .75, .45])
rng = np.random.default_rng(7)
G = rng.uniform(-1, 1, (3, 4096, 64, 2))


def octave(k, x, y):
    cx, cy = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - cx, y - cy
    q = lambda f: f * f * f * (f * (f * 6 - 15) + 10)
    u, v, s = q(fx), q(fy), 0.
    for a in (0, 1):
        for b in (0, 1):
            g = G[k, (cx + a) & 4095, (cy + b) & 63]
            s = s + (u if a else 1 - u) * (v if b else 1 - v) * (g[..., 0] * (fx - a) + g[..., 1] * (fy - b))
    return s


def ode(F, hz, z, dt):
    n = len(F); f = np.fft.rfftfreq(n, dt); r = f / hz
    return np.fft.irfft(np.fft.rfft(F) / (1 - r * r + 2j * z * r), n)


# 1. spectrum of one octave along a line, in cycles per cell
x = np.arange(0, 4000, 1 / 32.)
S = 0
for y in np.linspace(.05, 60.05, 48):
    n = octave(0, x, np.full_like(x, y)); s = np.abs(np.fft.rfft((n - n.mean()) * np.hanning(len(n)))) ** 2
    S = S + s
f = np.fft.rfftfreq(len(x), 1 / 32.); S = S / np.trapezoid(S, f) if hasattr(np, "trapezoid") else S / np.trapz(S, f)
edges = np.geomspace(.03, 6, 24)
c = [(np.sqrt(a * b), S[(f >= a) & (f < b)].mean()) for a, b in zip(edges[:-1], edges[1:])]
print("octave rms", octave(0, x, np.full_like(x, 3.3)).std())
print("spectrum k,S:", " ".join(f"{a:.2f}:{b:.4f}" for a, b in c))


def shape(k):  # fit used by sway.slang, unit area
    return 1.55 * (k * k + .05) / (k * k + .05 + .28) * np.exp(-1.9 * k ** 1.25)


print("fit          :", " ".join(f"{a:.2f}:{shape(a):.4f}" for a, b in c))
kk = np.linspace(0, 8, 8000); print("fit area", shape(kk).sum() * (kk[1] - kk[0]))

dt = 1 / 200.; t = np.arange(0, 2400, dt)
print("U hz zeta | rms F, truth, closed (forced, ring) | corr forced-truth now, with lag-free | ring share truth")
for name, hz, z in [("grass", 2., .15), ("shrub", 1.2, .12), ("branch", .9, .12), ("broadleaf 15 m", .32, .086), ("conifer 20 m", .24, .06)]:
    for U in (2., 5., 10.):
        F = raw = forced = 0; ring2 = 0.
        for k in range(3):
            v = U * CARRY[k] / CELL[k]; y = np.full_like(t, 7.37 + k * 11.1)
            n = AMP[k] * octave(k, 100 + t * v, y); raw = raw + n
            r = .55 * v / hz; q = .6  # octave centre over the plant's frequency; resonance taken out
            h = 1 / complex(1 - r * r, 2 * q * r)
            lag = -np.angle(h) / (2 * np.pi * .55 * v)
            forced = forced + abs(h) * AMP[k] * octave(k, 100 + (t - lag) * v, y)
            ring2 += (AMP[k] * .17) ** 2 * shape(hz / v) / v * np.pi / 4 * hz * (1 / z - 1 / q)
        X = ode(raw, hz, z, dt); m = slice(20000, None)
        # truth's part near resonance
        fr = np.fft.rfftfreq(len(t), dt); P = np.abs(np.fft.rfft(X - X.mean())) ** 2
        near = P[(fr > hz / 1.35) & (fr < hz * 1.35)].sum() / P.sum()
        tot = np.sqrt(forced[m].var() + ring2)
        print(f"{name:15s} {U:4.0f} {hz:4.2f} {z:.3f} | F {raw[m].std():.3f} true {X[m].std():.3f} closed {tot:.3f} ({forced[m].std():.3f}, {np.sqrt(ring2):.3f}) | "
              f"{np.corrcoef(forced[m], X[m])[0, 1]:.3f} {np.corrcoef(raw[m], X[m])[0, 1]:.3f} | {near:.2f}")
