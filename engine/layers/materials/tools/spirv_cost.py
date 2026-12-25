#!/usr/bin/env python3
"""Scalar arithmetic per entry point of a SPIR-V module (after slangc -O2, before the driver):
adds and multiplies, divisions, square roots, exp/pow/trig. Usage: spirv_cost.py FILE.spv"""
import struct
import sys

words = struct.unpack(f"<{len(d := open(sys.argv[1], 'rb').read()) // 4}I", d)
names, funcs, cur, i = {}, {}, None, 5
types = {}
while i < len(words):
    n, op = words[i] >> 16, words[i] & 0xFFFF
    a = words[i + 1 : i + n]
    if op == 15:  # OpEntryPoint
        raw = struct.pack(f"<{len(a) - 2}I", *a[2:])
        names[a[1]] = raw[: raw.index(0)].decode()
    elif op == 23:  # OpTypeVector
        types[a[0]] = a[2]
    elif op == 54:  # OpFunction
        cur = funcs.setdefault(a[1], {"add/mul": 0, "div": 0, "sqrt": 0, "exp/pow/trig": 0, "min/max/select": 0, "calls": []})
    elif cur is not None and a:
        k = types.get(a[0], 1)
        if op == 136:  # OpFDiv
            cur["div"] += k
        elif op == 148:  # OpDot
            cur["add/mul"] += 3
        elif op in (127, 129, 131, 133, 142):
            cur["add/mul"] += k
        elif op == 169 or 180 <= op <= 191:
            cur["min/max/select"] += k
        elif op == 57:
            cur["calls"].append(a[2])
        elif op == 12:  # GLSL.std.450
            f = a[3]
            if f in (31, 32):
                cur["sqrt"] += k
            elif 13 <= f <= 30:
                cur["exp/pow/trig"] += k
            elif f in (37, 40, 43, 79, 80, 81, 4):
                cur["min/max/select"] += k
            elif f in (46, 50):
                cur["add/mul"] += 2 * k
            elif f in (66, 69):
                cur["add/mul"] += 6
    i += n


def total(f):
    t = {k: v for k, v in funcs[f].items() if k != "calls"}
    for c in funcs[f]["calls"]:
        for k, v in total(c).items():
            t[k] += v
    return t


for f, name in names.items():
    print(f"{name:14}", "  ".join(f"{k} {v}" for k, v in total(f).items()))
