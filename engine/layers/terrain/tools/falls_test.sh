#!/bin/sh
# Tests of landforms/falls.rs, which needs creeks.rs beside it. Run on a pod: tools/remote layers/terrain/tools/falls_test.sh
# CREEKS: path of creeks.rs until form-sum has merged both. Arguments go to the test program.
set -e
src=$(dirname "$0")/../src/landforms
t=$(mktemp -d)
for f in site creeks; do
    [ $f = creeks ] && from=${CREEKS:-$src/creeks.rs} || from=$src/$f.rs
    sed -e '/^#\[path = "site.rs"\]$/d' -e 's/^mod site;$/use super::site;/' "$from" >"$t/$f.rs"
done
cp "$src/falls.rs" "$t/"
printf 'mod site;\nmod creeks;\nmod falls;\n' >"$t/lib.rs"
nice -n 15 rustc --edition 2024 -O -A warnings --test "$t/lib.rs" -o "$t/run"
nice -n 15 "$t/run" --test-threads 2 "$@"
