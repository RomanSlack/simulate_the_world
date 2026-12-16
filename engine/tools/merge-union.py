#!/usr/bin/env python3
"""Resolve git conflict markers in append-only files (journal, gallery index)
by keeping both sides: ours first, then theirs. Usage: tools/merge-union.py FILE..."""
import re, sys
pat = re.compile(r"<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", re.S)
for path in sys.argv[1:]:
    s = open(path).read()
    s2 = pat.sub(lambda m: m.group(1) + ("" if m.group(1).endswith("\n\n") or not m.group(2) else "") + m.group(2), s)
    open(path, "w").write(s2)
    print(f"{path}: {len(pat.findall(s))} conflict(s) resolved by union")
