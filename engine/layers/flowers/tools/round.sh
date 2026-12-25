#!/bin/bash
# Pod only: one round of the lane. round.sh TAG "views" ["modes"]: compile in a slot, then the
# crate's CPU tests, then the pictures. APP=0: tests only, no app build and no pictures.
set -uo pipefail
/root/l2/l2slot env RUSTUP_HOME=/root/fb2-rustup CARGO_BUILD_JOBS=3 layers/flowers/tools/compile.sh > /root/fb2-compile.log 2>&1
rc=$?
grep -E "^(error|warning)|slangc|\.slang\(|-->|^ *[0-9]+ +\||Finished|no build slot" -A1 /root/fb2-compile.log | grep -v "^--$" | head -90
[ $rc = 0 ] || { echo "COMPILE FAILED $rc"; exit $rc; }
STW_SKIP_GPU=1 RUSTUP_HOME=/root/fb2-rustup nice cargo test --release -p stw-flowers -- --nocapture > /root/fb2-test.log 2>&1
grep -E "^AGREE|^bake|communities,|panicked|test result|^test |^[0-9.]+$" -A1 /root/fb2-test.log | grep -vE "^--$|tris, flower" | cut -c1-240
[ "${APP:-1}" = 0 ] || layers/flowers/tools/meadow.sh "$@"
echo ROUND DONE
