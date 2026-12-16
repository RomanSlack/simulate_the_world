#!/bin/bash
# time-slider-0004: what an owner session hits on date steps (live replay path, scripted
# keys). Prints the reload log lines and the worst frame per scenario. Run via tools/remote.
set -uo pipefail
OUT=${1:-out/hitch}; mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A9 | head -40
BIN=$CARGO_TARGET_DIR/release/stw
P=(--headless --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2 --size 960x540)
k() { printf "%s key %s down\n%s key %s up\n" $1 $2 $(python3 -c "print($1+0.1)") $2; }
{ k 2.0 period; k 6.0 period; k 10.0 comma; k 10.5 comma; echo "16 quit"; } > $OUT/days.script
{ echo "2.0 key shift down"; k 2.1 period; echo "2.3 key shift up"; echo "10 quit"; } > $OUT/month.script
{ k 2.0 period; k 6.0 comma; echo "10 quit"; } > $OUT/snow.script
run() { n=$1; shift; tools/gpu-lock --shared timeout -k 10 300 $BIN "${P[@]}" "$@" --input-script $OUT/$n.script > $OUT/$n.log 2>&1 || echo "$n failed";
  echo "== $n"; grep -E "season data|loaded in|panick" $OUT/$n.log | cut -c1-170
  python3 - $OUT/$n.log <<'PY'
import sys,re,json
t=open(sys.argv[1]).read(); i=t.find('stw: summary {')
if i>=0:
    j=json.loads(t[i+13:t.index('\n}',i)+2]); print('worst frame %.0f ms, p99 %.0f ms, frames %d'%(j['frame_ms']['max'],j['frame_ms']['p99'],j['frames']))
PY
}
run days --utc 2012-06-25T21:00
run month --utc 2012-06-25T21:00
run snow --utc 2013-02-01T15:00 --snow
