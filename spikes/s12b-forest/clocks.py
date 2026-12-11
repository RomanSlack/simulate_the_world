"""Clock summary of an nvidia-smi 100 ms log: python3 clocks.py <pstate.csv>"""
import os
import sys

CMIN = float(os.environ.get("STW_CLK_MIN", "2500"))  # full clock threshold (reference GPU: 2500 MHz)

rows = []
for line in open(sys.argv[1]):
    f = [x.strip() for x in line.split(",")]
    if len(f) < 3:
        continue
    try:
        rows.append((f[1], float(f[2].split()[0])))
    except ValueError:
        pass
good = sum(1 for p, c in rows if p == "P0" and c >= CMIN)
clk = sorted(c for _, c in rows)
med = clk[len(clk) // 2] if clk else 0
print(f"== clocks: {len(rows)} samples, {good} at P0 >= {CMIN:.0f} MHz ({100 * good / max(len(rows), 1):.0f}%), median {med:.0f} MHz")
