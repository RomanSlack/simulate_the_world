"""Clock summary of an nvidia-smi 100 ms log: python3 clocks.py <pstate.csv>"""
import sys

rows = []
for line in open(sys.argv[1]):
    f = [x.strip() for x in line.split(",")]
    if len(f) < 3:
        continue
    try:
        rows.append((f[1], float(f[2].split()[0])))
    except ValueError:
        pass
good = sum(1 for p, c in rows if p == "P0" and c >= 2500)
clk = sorted(c for _, c in rows)
med = clk[len(clk) // 2] if clk else 0
print(f"== clocks: {len(rows)} samples, {good} at P0 >= 2500 MHz ({100 * good / max(len(rows), 1):.0f}%), median {med:.0f} MHz")
