#!/bin/bash
# Install terrain-0038's page sets (heights v6, albedo v6-fall, v6-june, v6-july) on a machine.
#
#   install_v6.sh SRC TERRAIN [ROCK1]
#
# SRC      holds v6, v6-fall, v6-june and v6-july
# TERRAIN  $STW_DATA/derived/terrain; needs v4 and albedo/ in it
# ROCK1    terrain-a's page set (rock1.sha256). Adds TERRAIN/v6-rock1: v6 with the rebuilt cliffs.
#          The engine does not take it by itself (ADR 0092 is Proposed): set STW_TERRAIN_PAGES to it.
#
# Adds folders and never changes one that exists. Files are checked against v6.sha256 before a
# folder gets its name, so a set is there whole or not at all. Levels 17 to 23 and checkpoints.bin
# of v6 are links to ../v4. Needs 1.5 GB, and 0.4 GB for ROCK1.
set -euo pipefail
[ $# -ge 2 ] || { sed -n '2,16p' "$0"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=$(realpath "$1"); T=$(realpath "$2"); ROCK=${3:+$(realpath "$3")}
[ -r "$T/v4/index.json" ] && [ -d "$T/albedo" ] || { echo "$T: no v4 or no albedo folder" >&2; exit 1; }

finish() { # PART FINAL: read-only like the other sets, then its real name
  chmod a-w "$1"/*.pages "$1/index.json"; mv -T "$1" "$2"; echo "installed $2"
}
for s in v6 v6-fall v6-june v6-july; do
  to=$T/$s; [ $s = v6 ] || to=$T/albedo/$s
  if [ -e "$to" ]; then echo "$to exists, left alone"; continue; fi
  part=$to.part; rm -rf "$part"; mkdir "$part"
  grep " $s/" "$HERE/v6.sha256" | while read -r _ f; do cp -L "$SRC/$f" "$part/"; done
  (cd "$part" && grep " $s/" "$HERE/v6.sha256" | sed "s| $s/| |" | sha256sum --quiet -c)
  if [ $s = v6 ]; then
    for f in L17 L18 L19 L20 L21 L22 L23; do ln -s ../v4/$f.pages "$part/"; done
    ln -s ../v4/checkpoints.bin "$part/"
    (cd "$part" && for f in L*.pages checkpoints.bin; do [ -r $f ] || { echo "v4 has no $f" >&2; exit 1; }; done)
  fi
  finish "$part" "$to"
done

[ -n "$ROCK" ] || exit 0
to=$T/v6-rock1; [ ! -e "$to" ] || { echo "$to exists, left alone"; exit 0; }
part=$to.part; rm -rf "$part"; mkdir "$part"
cp "$ROCK"/rock*.pages "$ROCK/L24.pages" "$part/"
(cd "$part" && sha256sum --quiet -c "$HERE/rock1.sha256")
for f in "$T"/v6/L*.pages; do ln -s "../v6/$(basename "$f")" "$part/"; done
ln -s ../v4/checkpoints.bin "$part/"
# rock1's changed pages sit inside v4's own region, where v6 keeps v4's heights (to 0.04 m), so
# its overlays and level 24 go on v6 as they are.
python3 -I - "$T/v6/index.json" "$ROCK/index.json" "$part/index.json" <<'P'
import json, sys
v6, rock = (json.load(open(p)) for p in sys.argv[1:3])
rocks = {l["level"]: l for l in rock["levels"]}
for l in v6["levels"]:
    if "overlay" in rocks.get(l["level"], {}):
        l["overlay"] = rocks[l["level"]]["overlay"]
have = {l["level"] for l in v6["levels"]}
v6["levels"] += [l for l in rock["levels"] if l["level"] not in have]
json.dump(v6, open(sys.argv[3], "w"), indent=1)
P
finish "$part" "$to"

# The bare-rock field fitted to those cliffs (wasatch_rock_field.py), if ROCK1 brings one.
[ -d "$ROCK/rock-field" ] || exit 0
to=$T/../geology/rock/v21q-rock1; [ ! -e "$to" ] || { echo "$to exists, left alone"; exit 0; }
part=$to.part; mkdir "$part"
cp "$ROCK/rock-field"/* "$part/"
(cd "$part" && sha256sum --quiet -c "$HERE/rock1-field.sha256")
finish "$part" "$to"
echo "Use both: STW_TERRAIN_PAGES=$T/v6-rock1 STW_GEOLOGY_ROCK=$(realpath "$to")"
