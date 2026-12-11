#!/usr/bin/env python3
"""Resolve git conflicts in LAYERS.md: for each layer row, keep the side with the
higher maturity level (M0..M5). Rows only on one side are kept."""
import re, sys
path = sys.argv[1] if len(sys.argv) > 1 else "LAYERS.md"
pat = re.compile(r"<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", re.S)
def level(row):
    m = re.search(r"\| M(\d) \|\s*$", row)
    return int(m.group(1)) if m else -1
def key(row):
    m = re.search(r"`([a-z0-9-]+)`", row)
    return m.group(1) if m else row
def resolve(m):
    ours, theirs = m.group(1).splitlines(), m.group(2).splitlines()
    best = {}
    order = []
    for row in ours + theirs:
        k = key(row)
        if k not in best:
            order.append(k); best[k] = row
        elif level(row) > level(best[k]):
            best[k] = row
    return "\n".join(best[k] for k in order) + "\n"
s = open(path).read()
n = len(pat.findall(s))
open(path, "w").write(pat.sub(resolve, s))
print(f"{path}: {n} conflict(s) resolved by max maturity")
