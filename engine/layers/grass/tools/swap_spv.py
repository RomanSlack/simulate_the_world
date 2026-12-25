#!/usr/bin/env python3
"""Copy of a built stw with another grass.spv inside, for trying a shader without cargo.
swap_spv.py STW OLD_SPV NEW_SPV OUT. The new module is padded with OpName to the old length."""
import struct, sys
exe, old, new, out = sys.argv[1:5]
b, o, n = (open(p, "rb").read() for p in (exe, old, new))
print("old", len(o), "new", len(n), "found", b.count(o))
assert b.count(o) == 1
w = list(struct.unpack(f"<{len(n)//4}I", n)); at = 5; first = 0; keep = w[:5]; ident = 0
while at < len(w):  # names are for people: drop them to make room
    size, op = w[at] >> 16, w[at] & 0xffff
    if op in (5, 6):
        first = first or len(keep); ident = ident or w[at + 1]
    else:
        keep += w[at:at + size]
    at += size
w = keep; gap, pad = len(o) // 4 - len(w), []
assert gap == 0 or gap > 2
while gap:
    k = min(gap, 60000); k -= 3 if gap - k in (1, 2) else 0
    pad += [(k << 16) | 5, ident] + [0x61616161] * (k - 3) + [0]; gap -= k
w[first:first] = pad
n = struct.pack(f"<{len(w)}I", *w); assert len(n) == len(o)
open(out, "wb").write(b.replace(o, n))
