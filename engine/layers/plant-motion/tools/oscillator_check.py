#!/usr/bin/env python3
"""Closed-form plant response of sway.slang against the true damped oscillator (numpy only).

The gust series at a fixed plant is the twin of wind.slang's octaves plus a random tail that
follows f^-5/3 above what the field draws. Truth: x'' + 2 z w x' + w^2 x = w^2 F, solved in
Fourier space over 40 minutes. Closed form: osc_air (each octave read once, at its own gain and
lag) plus ring_size. Prints the rms of both and the correlation of the forced part with the truth.
"""
import numpy as np

CELL = np.array([74., 27., 9.]); CARRY = np.array([1., .85, .7]); AMP = np.array([1.05, .75, .45])
VAR, Q = .0354, .6
rng = np.random.default_rng(7)
G = rng.uniform(-1, 1, (3, 4096, 64, 2))


def octave(k, x, y):
    cx, cy = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - cx, y - cy
    fade = lambda f: f * f * f * (f * (f * 6 - 15) + 10)
    u, v, s = fade(fx), fade(fy), 0.
    for a in (0, 1):
        for b in (0, 1):
            g = G[k, (cx + a) & 4095, (cy + b) & 63]
            s = s + (u if a else 1 - u) * (v if b else 1 - v) * (g[..., 0] * (fx - a) + g[..., 1] * (fy - b))
    return s


def shape(k, power):  # spectrum of one octave over cycles per cell, unit area for power 6
    return 1.33 / (1 + np.minimum(k / .72, 1e3) ** power)


def main():
    x = np.arange(0, 4000, 1 / 32.); S = 0
    for y in np.linspace(.05, 60.05, 48):
        n = octave(0, x, np.full_like(x, y)); S = S + np.abs(np.fft.rfft((n - n.mean()) * np.hanning(len(n)))) ** 2
    f = np.fft.rfftfreq(len(x), 1 / 32.); S = S / (S.sum() * f[1])
    for a, b in zip([.05, .2, .4, .6, .8], [.2, .4, .6, .8, 1.]):
        m = (f >= a) & (f < b); print(f"octave spectrum {a:.2f} to {b:.2f} cycles per cell: noise {S[m].mean():.3f} fit {shape(f[m], 6).mean():.3f}")
    dt = 1 / 100.; t = np.arange(0, 2400, dt); fr = np.fft.rfftfreq(len(t), dt)
    print("plant            U   Hz   damping | wind | bend true, closed form (forced, ring) | correlation of the forced part")
    for name, hz, z in [("grass", 1.8, .13), ("shrub", 1.2, .12), ("limb", .9, .12), ("broadleaf 15 m", .32, .09), ("conifer 20 m", .24, .06)]:
        for U in (2., 5., 10.):
            F = forced = 0.; ring2 = 0.
            for k in range(3):
                v = U * CARRY[k] / CELL[k]; y = np.full_like(t, 7.37 + k * 11.1)
                F = F + AMP[k] * octave(k, 100 + t * v, y)
                r = .55 * v / hz; h = 1 / complex(1 - r * r, 2 * Q * r)
                forced = forced + abs(h) * AMP[k] * octave(k, 100 + (t + np.angle(h) / (2 * np.pi * .55 * v)) * v, y)
                ring2 += VAR * AMP[k] ** 2 * shape(hz / v, 6 if k < 2 else 5 / 3) / v * np.pi / 4 * hz * (1 / z - 1 / Q)
            v = U * CARRY[2] / CELL[2]
            tail = VAR * AMP[2] ** 2 / v * np.maximum(shape(fr / v, 5 / 3) - shape(fr / v, 6), 0)
            noise = np.fft.rfft(rng.standard_normal(len(t))) * np.sqrt(tail / 2 / dt)
            r = fr / hz
            X = np.fft.irfft((np.fft.rfft(F) + noise) / (1 - r * r + 2j * z * r), len(t)); m = slice(10000, None)
            print(f"{name:15s} {U:3.0f} {hz:4.2f} {z:.3f}  | {F[m].std():.2f} | {X[m].std():.3f}, {np.sqrt(forced[m].var() + ring2):.3f} ({forced[m].std():.3f}, {np.sqrt(ring2):.3f}) | {np.corrcoef(forced[m], X[m])[0, 1]:.2f}")


main()


def largest_step(moving):  # reviewer 3's test: damping that follows the gust makes the lines jump
    t = np.arange(400, 420, 1 / 100.); v = 10 * CARRY / CELL
    n = sum(AMP[k] * octave(k, 100 + t * v[k], np.full_like(t, 7.37 + k * 11.1)) for k in range(3))
    speed = 10 * np.exp(1.35 * n); hz = .32; z = .075 + .003 * speed if moving else np.full_like(t, .09)
    line = lambda f, p: np.sin(2 * np.pi * ((t * np.round(f * 512) / 512 + p) % 1))
    r = .816 * (line(hz * (1 - 1.3 * z), .4) + line(hz * (1 + .3 * z), 1.39) + line(hz * (1 + 1.6 * z), 2.49))
    return np.abs(np.diff(r)).max()


print(f"largest step of a stem's ringing in 10 ms (rms 1): fixed lines {largest_step(False):.3f}, lines that follow the gust {largest_step(True):.3f}")
