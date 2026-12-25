#!/bin/bash
# All tests of stw-atmosphere on the pod, one result line each; logs in out/haze-ROUND (ADR 0184).
#   tools/remote env ROUND=N bench/haze_test.sh
export CARGO_BUILD_JOBS=3; L=out/haze-${ROUND:?}; mkdir -p "$L"
/root/l2/l2slot cargo test -p stw-atmosphere --no-run > "$L/test-build.txt" 2>&1; r=$?; echo "test build exit $r $(date +%T)"
[ $r = 0 ] || { grep -A8 '^error' "$L/test-build.txt" | head -30; exit 1; }
for t in "--lib" "--test distance" "--test cpu" "--test orbit" "--test sky" "--test irradiance" "--test aerial" "--test gpu"; do
  tools/gpu-lock --shared timeout 290 cargo test -p stw-atmosphere $t -- --nocapture > "$L/test${t// /}.txt" 2>&1
  echo "test $t exit $? $(grep -E '^test result' "$L/test${t// /}.txt" | cut -c1-60)"; grep -E 'panicked|FAILED$' -A1 "$L/test${t// /}.txt" | cut -c1-220 | head -12
done
grep -E "largest change|^day " "$L/test--lib.txt"
