# Light, mean colour, mean height and height per octave of what soil.cpp wrote.
import sys, numpy as np, numba as nb
U = 1 / 2048
@nb.njit(parallel=True, fastmath=True)
def light(h, t, el, az):
    # as soil_main: normal, 8 x 4 taps of sky, sun march; one patch with wrapped edges
    n = h.shape[0]; sun = np.zeros((n, n)); sky = np.zeros((n, n)); flat = np.zeros((n, n))
    ce, se = np.cos(el), np.sin(el); dx, dy = np.cos(az), np.sin(az)
    for y in nb.prange(n):
        for x in range(n):
            gx = (h[y, (x+1) % n] - h[y, x-1]) / (2*t); gy = (h[(y+1) % n, x] - h[y-1, x]) / (2*t)
            g = np.sqrt(gx*gx+gy*gy); k = min(1., 2.2/max(g, 1e-4)); gx *= k; gy *= k
            l = 1/np.sqrt(1+gx*gx+gy*gy)
            flat[y, x] = max(0., (-gx*dx*ce - gy*dy*ce + se)*l)/se
            occ = 0.
            for a in range(8):
                r = 2.2; rise = 0.
                for j in range(4):
                    q = h[int(y+np.sin(a*.7854)*r+.5) % n, int(x+np.cos(a*.7854)*r+.5) % n]
                    rise = max(rise, (q-h[y, x])/(r*t)); r *= 2.7
                occ += rise*rise/(1+rise*rise)
            sky[y, x] = (1-occ/8)*(.6+.4*l)
            v = 1.; s = 1.2; top = .09
            while v > 0 and s < 400:
                z = h[y, x] + .35*t + s*t*se/ce
                if z > top: break
                if h[int(y+dy*s+.5) % n, int(x+dx*s+.5) % n] > z: v = 0.
                s *= 1.12
            sun[y, x] = v
    return flat, sky, sun
def octaves(h, t):
    n = h.shape[0]; w = np.hanning(n)[:, None]*np.hanning(n)[None]; w /= np.sqrt((w*w).mean())
    yy, xx = np.mgrid[:n, :n]/n-.5; A = np.stack([np.ones(n*n), xx.ravel(), yy.ravel()], 1)
    r = h - (A @ np.linalg.lstsq(A, h.ravel(), rcond=None)[0]).reshape(n, n)
    P = np.abs(np.fft.fft2(r*w))**2/n**4; f = np.fft.fftfreq(n, t); k = np.hypot(f[:, None], f[None])
    b = [.32, .16, .10, .055, .03, .015, .0075, .004]
    return [1e3*np.sqrt(P[(k >= 1/b[i]) & (k < 1/b[i+1])].sum()) for i in range(len(b)-1)], b
for s, name in enumerate(["gravelly loam", "cracked clay", "sandy loam"]):
    print("==", name)
    for L in range(0, 7):
        n = 1024 >> L; t = U*2**L
        a = np.fromfile(f"{sys.argv[1]}/s{s}-L{L}.f32", np.float32).reshape(-1, n, n, 4).astype(float)
        y = a[..., 1:] @ [.2126, .7152, .0722]; R = []
        for p in range(len(a)):
            f, k, v = light(a[p, ..., 0], t, .8, .6)
            R.append([(y[p]*(.8*f*v+.2*k)).mean(), v.mean(), k.mean()])
        o, b = octaves(a[0, ..., 0], t); o = np.sqrt(np.mean([np.square(octaves(a[p, ..., 0], t)[0]) for p in range(len(a))], 0))
        print(f"texel {t*1e3:5.1f} mm | mean h {1e3*a[...,0].mean():6.2f} mm | rgb " + " ".join("%.4f" % c for c in a[..., 1:].mean((0, 1, 2))) + " | light %.4f (sun %.2f, sky %.2f)" % tuple(np.mean(R, 0)) + " | rms mm " + " ".join("%.2f" % q for q in o))
print("bands cm", b)
