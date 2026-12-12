import json, sys
g = {}
for line in open(sys.argv[1]):
    r = json.loads(line)
    if r.get("type") != "gpu": continue
    for k, v in r["passes"].items(): g.setdefault(k, []).append(v)
    g.setdefault("_total", []).append(r["gpu_ms_total"])
def q(v, p): v = sorted(v[48:] if len(v) > 96 else v); return v[min(len(v)-1, int(p*len(v)))]
for k in sorted(g, key=lambda k: -q(g[k], .5)):
    if q(g[k], .5) >= 0.02: print(f"{k:34s} p50 {q(g[k], .5):7.3f} p99 {q(g[k], .99):7.3f}")
