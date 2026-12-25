"""Builds sounding.json for les.py from the measured Salt Lake City radiosonde of 2012-07-08 00 UTC
(8 July 2012, 18:00 local daylight time on the 7th, station KSLC 72572), Iowa Environmental
Mesonet RAOB service: https://mesonet.agron.iastate.edu/json/raob.py?ts=201207080000&station=KSLC

Measured: mixed layer 315.2 to 316.1 K and 6.8 to 7.3 g/kg up to 3.8 km above sea level, dry air
above, condensation level 4.29 km. Changed on purpose: the mixed layer holds --qv g/kg instead of
7.1, which lowers cloud base to about 3.5 km, the height the valley photographs show.
"""
import argparse, json, os, urllib.request
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument('--qv', type=float, default=8.4)
a = ap.parse_args()
j = json.load(urllib.request.urlopen('https://mesonet.agron.iastate.edu/json/raob.py?ts=201207080000&station=KSLC', timeout=90))
P = j['profiles'][0]['profile']
r = np.array([(x['hght'], x['pres'], x['tmpc'], x['dwpc']) for x in P if None not in (x['hght'], x['pres'], x['tmpc'], x['dwpc'])], float)
w = np.array([(x['hght'], x['drct'], x['sknt']) for x in P if None not in (x['hght'], x['drct'], x['sknt'])], float)
z, p, T, Td = r.T
e = 6.112 * np.exp(17.67 * Td / (Td + 243.5))
q = 0.622 * e / (p - 0.378 * e)
th = (T + 273.15) * (1000 / p) ** 0.2857
spd, d = w[:, 2] * 0.5144, np.radians(w[:, 1])
fine = np.arange(1300, 8001, 10.0)
mean = lambda x, y, h: float(np.interp(fine, x, y)[abs(fine - h) <= 50].mean())
h = np.arange(1300, 7501, 100.0)
theta = np.array([mean(z, th, x) for x in h])
qv = np.array([mean(z, q, x) for x in h])
theta[h < 3300] = mean(z, th, 3300) - 0.0002 * (3300 - h[h < 3300])
top = np.clip((3900 - h) / 400, 0, 1)  # the added moisture ends at the top of the mixed layer
qv = np.maximum(qv, qv + (a.qv / 1000 - qv) * top)
out = dict(z=h.tolist(), theta=[round(x, 3) for x in theta.tolist()], qv=[round(x, 6) for x in qv.tolist()],
           u=[round(mean(w[:, 0], -spd * np.sin(d), x), 2) for x in h], v=[round(mean(w[:, 0], -spd * np.cos(d), x), 2) for x in h],
           p0=round(float(np.interp(1300, z, p)) * 100, 1), source='KSLC 2012-07-08 00Z, IEM RAOB; mixed layer moistened, see sounding.py')
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sounding.json'), 'w'), indent=0)
print(out['p0'], list(zip(out['z'], out['theta'], out['qv']))[::5])
