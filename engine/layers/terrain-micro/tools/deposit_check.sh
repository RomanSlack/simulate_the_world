#!/bin/bash
# Deposit (ADR 0187): one build, the crate's CPU tests, then each pose with the walks (old) and with
# the deposit (new) from the same binary.
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/deposit_check.sh OUT "views" [both|new] [stw flags]
set -uo pipefail
[ -d /root/boulders-b2-rustup ] && export RUSTUP_HOME=/root/boulders-b2-rustup
export BOULDERS_TARGET=/root/target/boulders-b2 CARGO_TARGET_DIR=/root/target/boulders-b2 CARGO_BUILD_JOBS=3 STW_SKIP_GPU=1
OUT=$1; VIEWS=$2; WHICH=${3:-both}; shift 3; mkdir -p "$OUT"
if [ -z "${NOBUILD:-}" ]; then
  find layers/terrain-micro layers/geology apps/stw \( -name '*.slang' -o -name '*.rs' \) -exec touch {} +
  /root/l2/l2slot bash -c '[ $(date -u +%H%M) -lt 0815 ] || { echo "no slot before 01:15 MST, not built"; exit 75; }; cargo build --release -p stw-app && cargo test --release --no-run -p stw-terrain-micro --lib' > "$OUT/build.txt" 2>&1 \
    || { grep -E "^error|slangc failed|not built|l2slot:" -A14 "$OUT/build.txt" | head -90; tail -3 "$OUT/build.txt"; exit 1; }
  grep -E "^warning" -A6 "$OUT/build.txt" | head -20
  nice cargo test --release -p stw-terrain-micro --lib 2>&1 | grep -E "^test |panicked|gap|mean|result" -A2 | head -50
fi
for v in $VIEWS; do
  [ "$WHICH" = new ] || NOBUILD=1 layers/terrain-micro/tools/boulder_views.sh "$OUT/old" "$v" "$@"
  STW_DEPOSIT=1 STW_TALUS_LOG=1 NOBUILD=1 layers/terrain-micro/tools/boulder_views.sh "$OUT/new" "$v" "$@"
  n=$v; case $v in at:*) n=${v#at:}; n=${n%%:*};; esac
  [ -f "$OUT/old/$n.jpg" ] && python3 layers/terrain-micro/tools/pair.py "$OUT/old/$n.jpg" "$OUT/new/$n.jpg" "$OUT/pair-$n.jpg"
done
