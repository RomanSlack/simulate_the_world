#!/bin/bash
# Takes landform generators from their lanes' pushed branches into src/landforms and rewrites the import so
# they compile inside the crate. Run from engine/:  layers/terrain/tools/landforms_gather.sh <lane>...
set -uo pipefail
D=layers/terrain/src/landforms
mkdir -p docs/research/landforms
for lane in "$@"; do
  b=origin/swarm/form-$lane x=${lane//-/_}
  src=$(git show "$b:engine/$D/$x.rs" 2>/dev/null) || { echo "$lane: not pushed"; continue; }
  sed -E \
    -e '/^#\[cfg\(feature = "in_crate"\)\]$/,+1d' \
    -e '/^ *#\[cfg\(not\(feature = "in_crate"\)\)\]$/d' \
    -e '/^#\[path = "site.rs"\]$/d' \
    -e 's/^fn raw\(s: &Site, seed/pub &/' \
    -e 's/^(pub )?mod site;.*$/use super::site;/' <<< "$src" \
    | awk '!d && !/^\/\/!/ { print "#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]"; d = 1 } { print }' > "$D/$x.rs"
  if doc=$(git show "$b:engine/docs/research/landforms/$x.md" 2>/dev/null); then echo "$doc" > "docs/research/landforms/$x.md"; doc=note; else doc="no note"; fi
  echo "$lane $(git log -1 --format='%h %cd' --date=format:%H:%M "$b"), $doc"
done
