#!/usr/bin/env python3
"""Rewrite the root Cargo.toml `members` list from what exists on disk
(every layers/*/Cargo.toml and apps/*/Cargo.toml, plus bench/Cargo.toml). Use after merges."""
import re, glob, os
os.chdir(os.path.join(os.path.dirname(__file__), ".."))
s = open("Cargo.toml").read()
names = sorted(os.path.dirname(p) for p in glob.glob("layers/*/Cargo.toml"))
names += sorted(os.path.dirname(p) for p in glob.glob("apps/*/Cargo.toml"))
if os.path.exists("bench/Cargo.toml"):
    names.append("bench")
block = "members = [\n" + "".join(f'    "{n}",\n' for n in names) + "]\n"
start = s.index("members = [")
end = s.index("\n[", start)  # next table header
s = s[:start] + block + s[end:]
open("Cargo.toml", "w").write(s)
print(block)
