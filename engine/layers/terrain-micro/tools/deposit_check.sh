#!/bin/bash
# Deposit (ADR 0187): build once, then the same poses with the walks and with the deposit.
# Pod: STW_REMOTE_WT=/root/wt tools/remote layers/terrain-micro/tools/deposit_check.sh OUT "views" [both|new]
set -uo pipefail
[ -d /root/boulders-b2-rustup ] && export RUSTUP_HOME=/root/boulders-b2-rustup
export BOULDERS_TARGET=${BOULDERS_TARGET:-/root/target/boulders-b2} CARGO_TARGET_DIR=/root/target/boulders-b2
OUT=$1; VIEWS=$2; WHICH=${3:-both}; shift 3
if [ -z "${NOBUILD:-}" ]; then
  find layers/terrain-micro layers/geology apps/stw -name '*.slang' -exec touch {} +
  /root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)|slangc failed" -A14 | head -90
  [ "${PIPESTATUS[0]}" = 0 ] || { echo "build failed"; exit 1; }
fi
for v in $VIEWS; do
  [ "$WHICH" = new ] || NOBUILD=1 layers/terrain-micro/tools/boulder_views.sh "$OUT/old" "$v" "$@"
  STW_DEPOSIT=1 NOBUILD=1 layers/terrain-micro/tools/boulder_views.sh "$OUT/new" "$v" "$@"
  n=$v; case $v in at:*) n=${v#at:}; n=${n%%:*};; esac; [ -f "$OUT/old/$n.jpg" ] && python3 layers/terrain-micro/tools/pair.py "$OUT/old/$n.jpg" "$OUT/new/$n.jpg" "$OUT/pair-$n.jpg"
done
